use std::io::{self, Error, Write};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::process::ExitCode;

use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::{Errno, read};
use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use rustix::termios::{
    InputModes, LocalModes, OptionalActions, QueueSelector, SpecialCodeIndex, Termios, tcflush,
    tcgetattr, tcsetattr,
};
use rustix::time::Timespec;

use super::begin::{What, this_program};
use super::front::{Front, Typed};
use super::greetd::{Greetd, Request, from_environment};
use super::letters::shows_letters;
use super::rules::{Act, Kind, Pass, Rules, Word};
use super::sessions::{folders, listed, programs};
use super::slept::{Slept, Time, awake};
use crate::service::ROOT;

const LOOKS_EVERY_MS: Time = 1_000;
const WELCOME: &str = "\nBach's text login. Enter alone at the password starts over. Ctrl+Alt+F2 leads to another console.\n";

pub fn once() -> ExitCode {
    match lets_somebody_in() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "bach-guard: {error}");
            ExitCode::FAILURE
        }
    }
}

fn lets_somebody_in() -> io::Result<()> {
    let _ = shows_letters(io::stdin());
    set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
    let greetd = from_environment()?;
    let (sessions, trouble) = match listed(&folders(), &programs(), ROOT) {
        Ok(sessions) => (sessions, None),
        Err(why) => (Vec::new(), Some(why)),
    };
    let choices = sessions.into_iter().map(What::Session);
    let (input, output) = (io::stdin(), io::stdout());
    let console = Console::over(input.as_fd())?;
    let choices: Vec<What> = choices.chain([What::Shell]).collect();
    Login {
        rules: Rules::new(choices.len()),
        greetd,
        choices,
        trouble,
        guard: this_program()?,
        clocks: &Slept::so_far,
        input: console.input,
        output: &mut output.lock(),
        front: Front::new(),
        note: None,
        ended: false,
    }
    .runs()
}

const USUAL: LocalModes = LocalModes::ICANON
    .union(LocalModes::ISIG)
    .union(LocalModes::IEXTEN)
    .union(LocalModes::ECHO)
    .union(LocalModes::ECHOE)
    .union(LocalModes::ECHOK);

pub struct Console<F: AsFd> {
    pub input: F,
    before: Termios,
}

impl<F: AsFd + Copy> Console<F> {
    pub fn over(input: F) -> io::Result<Console<F>> {
        let mut before = tcgetattr(input)?;
        before.local_modes |= USUAL;
        Console::quiet(input, before)
    }

    pub fn borrowed(input: F) -> io::Result<Console<F>> {
        Console::quiet(input, tcgetattr(input)?)
    }

    fn quiet(input: F, before: Termios) -> io::Result<Console<F>> {
        let mut quiet = before.clone();
        quiet.local_modes -= USUAL | LocalModes::ECHONL;
        quiet.input_modes -= InputModes::IXON | InputModes::ISTRIP | InputModes::BRKINT;
        quiet.input_modes |= InputModes::IGNBRK;
        quiet.special_codes[SpecialCodeIndex::VMIN] = 1;
        quiet.special_codes[SpecialCodeIndex::VTIME] = 0;
        tcsetattr(input, OptionalActions::Flush, &quiet)?;
        Ok(Console { input, before })
    }
}

impl<F: AsFd> Drop for Console<F> {
    fn drop(&mut self) {
        let _ = tcsetattr(&self.input, OptionalActions::Flush, &self.before);
    }
}

struct Login<'a, F: AsFd> {
    rules: Rules,
    greetd: Greetd,
    choices: Vec<What>,
    trouble: Option<String>,
    guard: PathBuf,
    clocks: &'a dyn Fn() -> Option<Slept>,
    input: F,
    output: &'a mut dyn Write,
    front: Front,
    note: Option<Slept>,
    ended: bool,
}

impl<F: AsFd> Login<'_, F> {
    fn runs(mut self) -> io::Result<()> {
        self.shows(WELCOME)?;
        let acts = self.rules.somebody_came(awake());
        self.does(acts)?;
        while !self.ended {
            if self.slept() {
                self.sleep_is_over()?;
            }
            let now = awake();
            let acts = self.rules.tick(now);
            self.does(acts)?;
            if self.ended {
                break;
            }
            let (spoke, typed) = self.waits(now)?;
            if self.slept() {
                self.sleep_is_over()?;
                continue;
            }
            if spoke && let Some(said) = self.greetd.hears()? {
                let acts = self.rules.greetd_said(said, awake());
                self.does(acts)?;
            } else if typed {
                self.hears_a_key()?;
            }
        }
        Ok(())
    }

    fn slept(&self) -> bool {
        let Some(note) = self.note else {
            return false;
        };
        note.since((self.clocks)())
    }

    fn sleep_is_over(&mut self) -> io::Result<()> {
        self.note = None;
        self.front.empties();
        self.forgets_what_waits()?;
        self.shows("\nThe computer slept. Please begin again.\n")?;
        let acts = self.rules.somebody_came(awake());
        self.does(acts)
    }

    fn forgets_what_waits(&self) -> io::Result<()> {
        Ok(tcflush(&self.input, QueueSelector::IFlush)?)
    }

    fn waits(&self, now: Time) -> io::Result<(bool, bool)> {
        let due = self.rules.due().map_or(LOOKS_EVERY_MS, |due| {
            due.saturating_sub(now).clamp(1, LOOKS_EVERY_MS)
        });
        let limit = Timespec {
            tv_sec: i64::try_from(due / 1_000).unwrap_or(1),
            tv_nsec: i64::try_from(due % 1_000 * 1_000_000).unwrap_or(0),
        };
        let keys = if self.rules.asked().is_some() {
            PollFlags::IN
        } else {
            PollFlags::empty()
        };
        let mut polled = [
            PollFd::new(&self.greetd, PollFlags::IN),
            PollFd::new(&self.input, keys),
        ];
        match poll(&mut polled, Some(&limit)) {
            Ok(_) | Err(Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
        let [greetd, input] = polled.map(|fd| !fd.revents().is_empty());
        Ok((greetd, input))
    }

    fn hears_a_key(&mut self) -> io::Result<()> {
        let mut byte = [0];
        match read(&self.input, &mut byte[..]) {
            Ok(1) => {}
            Ok(_) => return Err(Error::other("the console is gone")),
            Err(Errno::INTR | Errno::AGAIN) => return Ok(()),
            Err(error) => return Err(error.into()),
        }
        let [byte] = byte;
        let output = &mut self.output;
        let typed = self.front.takes(byte, &mut |text| {
            let _ = output.write_all(text.as_bytes());
        });
        self.output.flush()?;
        match (typed, self.rules.asked()) {
            (Typed::Nothing, _) | (_, None) => Ok(()),
            (Typed::TooLong, Some(_)) => {
                self.shows("\nThat was too long. Nothing of it counts.\n")?;
                self.front.empties();
                self.prompts_again()
            }
            (Typed::Entry, Some(kind)) => {
                self.shows("\n")?;
                self.hears_an_entry(kind)
            }
        }
    }

    fn hears_an_entry(&mut self, kind: Kind) -> io::Result<()> {
        let now = awake();
        let entry = self.front.entry().trim_ascii();
        let acts = match kind {
            Kind::Session => {
                let choice = std::str::from_utf8(entry).ok();
                let choice = choice.filter(|text| text.bytes().all(|byte| byte.is_ascii_digit()));
                match choice.and_then(|text| text.parse().ok()) {
                    Some(choice) if (1..=self.choices.len()).contains(&choice) => {
                        self.rules.chosen(choice, now)
                    }
                    _ => {
                        self.front.empties();
                        self.shows("Only one of these numbers counts.\n")?;
                        return self.prompts_again();
                    }
                }
            }
            Kind::Secret if self.front.entry().is_empty() => self.rules.given_up(now),
            Kind::Name => self.rules.answered(entry.is_empty(), now),
            Kind::Secret | Kind::Open => self.rules.answered(self.front.entry().is_empty(), now),
        };
        let done = self.does(acts);
        self.front.empties();
        done
    }

    fn prompts_again(&mut self) -> io::Result<()> {
        match self.rules.asked() {
            Some(kind) => {
                let text = self.rules.text().to_string();
                self.prompts(kind, &text)
            }
            None => Ok(()),
        }
    }

    fn does(&mut self, acts: Vec<Act>) -> io::Result<()> {
        for act in acts {
            match act {
                Act::Note => {
                    self.note = (self.clocks)();
                    if self.note.is_none() {
                        return Err(Error::other("the clocks of this computer cannot be read"));
                    }
                    self.forgets_what_waits()?;
                }
                Act::Say(word) => self.says(word)?,
                Act::Pass(pass) if pass != Pass::Cancel && self.slept() => {
                    self.rules.nothing_was_sent();
                    return self.sleep_is_over();
                }
                Act::Pass(pass) => self.passes(pass)?,
                Act::Started => self.ended = true,
                Act::GiveUp(why) => {
                    return Err(Error::other(format!("nobody can log in here: {why}")));
                }
                Act::Fail(why) => return Err(Error::other(why)),
            }
        }
        Ok(())
    }

    fn passes(&mut self, pass: Pass) -> io::Result<()> {
        let sent = match pass {
            Pass::Cancel => {
                self.front.empties();
                self.greetd.sends(Request::Cancel)
            }
            Pass::Name => {
                let name = self.front.entry().trim_ascii();
                self.greetd.sends(Request::Create(name))
            }
            Pass::Answer => self.greetd.sends(Request::Answer(self.front.entry())),
            Pass::Nothing => self.greetd.sends(Request::Nothing),
            Pass::Start(choice) => {
                let what = choice.checked_sub(1).and_then(|at| self.choices.get(at));
                let (Some(what), Some(note)) = (what, self.note) else {
                    return Err(Error::other("nobody chose what to start"));
                };
                self.greetd.sends(Request::Start {
                    command: &what.command(&self.guard, note),
                    told: &what.told(),
                })
            }
        };
        sent.map_err(|error| Error::other(format!("greetd does not listen: {error}")))
    }

    fn says(&mut self, word: Word) -> io::Result<()> {
        match word {
            Word::Ask { kind, text, .. } => {
                if matches!(kind, Kind::Open | Kind::Session) {
                    self.forgets_what_waits()?;
                }
                self.front.asks(kind);
                if kind == Kind::Session {
                    self.lists()?;
                }
                self.prompts(kind, &text)
            }
            Word::Checking => Ok(()),
            Word::Wrong(why) | Word::Says(why) => self.shows(&format!("{why}\n")),
            Word::Starting => self.shows("The session starts.\n"),
            Word::Unable(_) => Ok(()),
        }
    }

    fn lists(&mut self) -> io::Result<()> {
        let mut text = String::from("\n");
        if let Some(why) = &self.trouble {
            text.push_str(&format!("The sessions cannot be listed: {why}\n"));
        }
        for (number, what) in (1..).zip(&self.choices) {
            let title = match what {
                What::Session(session) => &session.title,
                What::Shell => "Your shell, here on this console",
            };
            text.push_str(&format!("{number:>3}  {title}\n"));
        }
        self.shows(&text)
    }

    fn prompts(&mut self, kind: Kind, text: &str) -> io::Result<()> {
        match (kind, text) {
            (Kind::Name, _) => self.shows("\nName: "),
            (Kind::Session, _) => self.shows("Number: "),
            (Kind::Secret, "") => self.shows("Password: "),
            (Kind::Open, "") => self.shows("Answer: "),
            (Kind::Secret | Kind::Open, text) => self.shows(&format!("{text} ")),
        }
    }

    fn shows(&mut self, text: &str) -> io::Result<()> {
        self.output.write_all(text.as_bytes())?;
        self.output.flush()
    }
}

#[cfg(test)]
pub mod tests {
    use std::cell::Cell;
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{JoinHandle, sleep, spawn};
    use std::time::{Duration, Instant};

    use rustix::fs::{Mode, OFlags, open};
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

    use super::super::sessions::from_text;
    use super::*;

    const PATIENCE: Duration = Duration::from_secs(20);
    const SUCCESS: &str = r#"{"type":"success"}"#;
    const NO: &str =
        r#"{"type":"error","error_type":"auth_error","description":"pam_authenticate: AUTH_ERR"}"#;
    const PASSWORD: &str =
        r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#;
    const CANCEL: &str = r#"{"type":"cancel_session"}"#;

    struct Stage {
        keys: File,
        screen: Arc<Mutex<String>>,
        seen: Cell<usize>,
        greetd: UnixStream,
        slept: Arc<AtomicU64>,
        sleeps_at_the_next_line: Arc<AtomicU64>,
        login: JoinHandle<io::Result<()>>,
        console: OwnedFd,
    }

    pub fn console() -> (OwnedFd, OwnedFd) {
        let flags = OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC;
        let ours = openpt(flags).expect("a terminal");
        grantpt(&ours).expect("its rights");
        unlockpt(&ours).expect("open to all");
        let name = ptsname(&ours, Vec::new()).expect("its name");
        let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
        (
            ours,
            open(&name, flags, Mode::empty()).expect("its other end"),
        )
    }

    struct Screen {
        file: File,
        slept: Arc<AtomicU64>,
        sleeps_at_the_next_line: Arc<AtomicU64>,
    }

    impl Write for Screen {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.contains(&b'\n') {
                let slept = self.sleeps_at_the_next_line.swap(0, Ordering::SeqCst);
                self.slept.fetch_add(slept, Ordering::SeqCst);
            }
            self.file.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }

    fn a_session() -> What {
        let entry = "[Desktop Entry]\nName=Bach\nExec=bach";
        What::Session(from_text(entry, "bach").expect("a session"))
    }

    fn login<'a>(
        greetd: UnixStream,
        clocks: &'a dyn Fn() -> Option<Slept>,
        input: &'a OwnedFd,
        output: &'a mut dyn Write,
    ) -> Login<'a, &'a OwnedFd> {
        Login {
            rules: Rules::new(2),
            greetd: Greetd::over(greetd).expect("a line"),
            choices: vec![a_session(), What::Shell],
            trouble: Some("no folder".to_string()),
            guard: PathBuf::from("/x/bach-guard"),
            clocks,
            input,
            output,
            front: Front::new(),
            note: None,
            ended: false,
        }
    }

    fn stage() -> Stage {
        stage_whose_clock_fails_at(0)
    }

    fn stage_whose_clock_fails_at(reading: u64) -> Stage {
        let (ours, console) = console();
        let (greetd, theirs) = UnixStream::pair().expect("a line");
        greetd.set_read_timeout(Some(PATIENCE)).expect("a limit");
        let slept = Arc::new(AtomicU64::new(5_000));
        let clock = Arc::clone(&slept);
        let mut left = tcgetattr(&console).expect("its modes");
        left.local_modes -= LocalModes::ECHO | LocalModes::ICANON;
        tcsetattr(&console, OptionalActions::Now, &left).expect("as a killed login left it");
        let input = console.try_clone().expect("a copy");
        let sleeps_at_the_next_line = Arc::new(AtomicU64::new(0));
        let mut output = Screen {
            file: File::from(console.try_clone().expect("a copy")),
            slept: Arc::clone(&slept),
            sleeps_at_the_next_line: Arc::clone(&sleeps_at_the_next_line),
        };
        let runs = spawn(move || {
            let console = Console::over(&input)?;
            let readings = Cell::new(0);
            let clocks = || {
                readings.set(readings.get() + 1);
                let slept = Slept::from_text(&clock.load(Ordering::SeqCst).to_string());
                slept.filter(|_| readings.get() != reading)
            };
            login(theirs, &clocks, console.input, &mut output).runs()
        });
        let keys = File::from(ours);
        let screen = Arc::new(Mutex::new(String::new()));
        let (mut reads, shown) = (keys.try_clone().expect("a copy"), Arc::clone(&screen));
        spawn(move || {
            let mut bytes = [0; 4_096];
            while let Ok(read @ 1..) = reads.read(&mut bytes) {
                let text = String::from_utf8_lossy(&bytes[..read]);
                shown.lock().expect("a screen").push_str(&text);
            }
        });
        Stage {
            keys,
            screen,
            seen: Cell::new(0),
            greetd,
            slept,
            sleeps_at_the_next_line,
            login: runs,
            console,
        }
    }

    impl Stage {
        fn types(&mut self, keys: &str) {
            self.keys.write_all(keys.as_bytes()).expect("typed");
        }

        fn sees(&self, text: &str) {
            let begun = Instant::now();
            loop {
                let screen = self.screen.lock().expect("a screen");
                let new = screen.get(self.seen.get()..).unwrap_or_default();
                if let Some(at) = new.find(text) {
                    self.seen.set(self.seen.get() + at + text.len());
                    return;
                }
                assert!(begun.elapsed() < PATIENCE, "no `{text}` in `{new}`");
                drop(screen);
                sleep(Duration::from_millis(2));
            }
        }

        fn never_showed(&self, text: &str) {
            let screen = self.screen.lock().expect("a screen");
            assert!(!screen.contains(text), "{screen}");
        }

        fn hears(&mut self) -> String {
            let mut head = [0; 4];
            self.greetd.read_exact(&mut head).expect("a length");
            let mut message = vec![0; u32::from_ne_bytes(head) as usize];
            self.greetd.read_exact(&mut message).expect("a message");
            String::from_utf8(message).expect("a text")
        }

        fn answers(&mut self, message: &str) {
            let length = u32::try_from(message.len()).expect("a short text");
            self.greetd.write_all(&length.to_ne_bytes()).expect("room");
            self.greetd.write_all(message.as_bytes()).expect("room");
        }

        fn asks_for_a_name(&mut self) {
            assert_eq!(self.hears(), CANCEL);
            self.answers(SUCCESS);
            self.sees("Name: ");
        }

        fn is_told(&mut self, name: &str) {
            self.types(&format!("{name}\r"));
            assert_eq!(self.hears(), created(name));
            self.answers(PASSWORD);
            self.sees("Password: ");
        }
    }

    fn created(name: &str) -> String {
        format!(r#"{{"type":"create_session","username":"{name}"}}"#)
    }

    fn answered(password: &str) -> String {
        format!(r#"{{"type":"post_auth_message_response","response":"{password}"}}"#)
    }

    #[test]
    fn a_wrong_and_a_right_password_and_only_a_number_of_the_list() {
        let mut stage = stage();
        stage.asks_for_a_name();
        stage.is_told("kim");
        stage.types("hunter3\r");
        assert_eq!(stage.hears(), answered("hunter3"));
        stage.answers(NO);
        stage.sees("not right");
        stage.asks_for_a_name();
        stage.is_told("kim");
        stage.types("hunter2\r");
        assert_eq!(stage.hears(), answered("hunter2"));
        stage.answers(SUCCESS);
        stage.sees("no folder");
        stage.sees("  2  Your shell");
        stage.sees("Number: ");
        for wrong in ["0", "3", "rm -rf x", "", "+1"] {
            stage.types(&format!("{wrong}\r"));
            stage.sees("Only one of these numbers counts");
            stage.sees("Number: ");
        }
        stage.types("2\r");
        assert_eq!(
            stage.hears(),
            r#"{"type":"start_session","cmd":["'/x/bach-guard'","--begin","5000","shell"],"env":["XDG_SESSION_TYPE=tty"]}"#
        );
        stage.never_showed("hunter");
        stage.answers(SUCCESS);
        stage.login.join().expect("no panic").expect("a clean end");
        let modes = tcgetattr(&stage.console).expect("its modes").local_modes;
        assert!(modes.contains(LocalModes::ECHO | LocalModes::ICANON | LocalModes::ISIG));
    }

    #[test]
    fn a_password_typed_before_its_question_counts_and_is_not_shown() {
        let mut stage = stage();
        stage.asks_for_a_name();
        stage.types("kim\rhunter2\r");
        assert_eq!(stage.hears(), created("kim"));
        sleep(Duration::from_millis(50));
        stage.answers(PASSWORD);
        assert_eq!(stage.hears(), answered("hunter2"));
        stage.answers(NO);
        stage.types("left over");
        assert_eq!(stage.hears(), CANCEL);
        sleep(Duration::from_millis(50));
        stage.answers(SUCCESS);
        stage.sees("Name: ");
        stage.is_told("alex");
        stage.never_showed("hunter");
    }

    #[test]
    fn a_sleep_throws_away_what_was_typed_and_what_greetd_holds() {
        let mut stage = stage();
        stage.asks_for_a_name();
        stage.is_told("kim");
        stage.types("hunter2");
        sleep(Duration::from_millis(50));
        stage.slept.fetch_add(60_000, Ordering::SeqCst);
        stage.types("\r");
        stage.asks_for_a_name();
        stage.is_told("alex");
        stage.types("other\r");
        assert_eq!(stage.hears(), answered("other"));
        stage.slept.fetch_add(60_000, Ordering::SeqCst);
        stage.sees("The computer slept");
        stage.answers(SUCCESS);
        stage.asks_for_a_name();
    }

    #[test]
    fn a_clock_that_cannot_be_read_once_counts_as_a_sleep() {
        let (note, before_the_keys) = (1, 2);
        let mut stage = stage_whose_clock_fails_at(note + before_the_keys);
        stage.asks_for_a_name();
        stage.types("kim\r");
        stage.sees("The computer slept");
        stage.asks_for_a_name();
        stage.is_told("alex");
    }

    #[test]
    fn a_sleep_in_the_moment_of_enter_sends_nothing() {
        let mut stage = stage();
        stage.asks_for_a_name();
        stage.is_told("kim");
        stage
            .sleeps_at_the_next_line
            .store(60_000, Ordering::SeqCst);
        stage.types("hunter2\r");
        stage.asks_for_a_name();
        stage.is_told("alex");
        stage.never_showed("hunter");
    }

    #[test]
    fn what_was_typed_early_is_no_answer_to_a_question_that_shows_it() {
        let mut stage = stage();
        stage.asks_for_a_name();
        stage.types("kim\rhunter2\r");
        assert_eq!(stage.hears(), created("kim"));
        sleep(Duration::from_millis(50));
        stage.answers(
            r#"{"type":"auth_message","auth_message_type":"visible","auth_message":"Code:"}"#,
        );
        stage.sees("Code: ");
        stage.types("77\r2\r");
        assert_eq!(stage.hears(), answered("77"));
        sleep(Duration::from_millis(50));
        stage.answers(SUCCESS);
        stage.sees("Number: ");
        stage.types("1\r");
        assert_eq!(
            stage.hears(),
            r#"{"type":"start_session","cmd":["'/x/bach-guard'","--begin","5000","session","bach"],"env":["XDG_SESSION_TYPE=wayland","XDG_SESSION_DESKTOP=bach","XDG_CURRENT_DESKTOP=bach"]}"#
        );
        stage.never_showed("hunter");
    }

    #[test]
    fn a_login_that_is_cancelled_forgets_what_was_typed_at_once() {
        let (_keys, input) = console();
        let (_greetd, line) = UnixStream::pair().expect("a line");
        let mut output = Vec::new();
        let clocks = || Slept::from_text("0");
        let mut login = login(line, &clocks, &input, &mut output);
        for byte in *b"hunter2" {
            login.front.takes(byte, &mut |_| {});
        }
        assert!(!login.front.entry().is_empty());
        login.does(vec![Act::Pass(Pass::Cancel)]).expect("sent");
        assert!(login.front.entry().is_empty());
    }

    #[test]
    fn enter_alone_starts_over_and_the_keys_that_end_programs_do_nothing() {
        let mut stage = stage();
        stage.asks_for_a_name();
        stage.types("\u{3}\u{1a}\u{1c}\u{4}\u{13}");
        stage.is_told("kim");
        stage.types(&"x".repeat(600));
        stage.types("\r");
        stage.sees("too long");
        stage.sees("Password: ");
        stage.types("\r");
        stage.asks_for_a_name();
        assert!(!stage.login.is_finished());
    }

    #[test]
    fn a_greetd_that_goes_away_ends_it_with_a_failure() {
        let mut stage = stage();
        stage.asks_for_a_name();
        drop(stage.greetd);
        assert!(stage.login.join().expect("no panic").is_err());
    }
}

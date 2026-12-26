use std::ffi::{CStr, CString};
use std::io::{self, Error, ErrorKind, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::thread::Builder;
use std::time::Duration;

use bach_secret::Secret;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use rustix::process::geteuid;
use rustix::time::Timespec;

use super::begin::What;
use super::greetd::{Greetd, Request, from_environment};
use super::last::{FOLDER, Keeps, Last};
use super::rules::{Act, Kind, Pass, Rules, Word};
use super::sessions::{Session, folders, listed, programs};
use super::slept::{Slept, Time, awake};
use super::words::{FromBach, FromProgram, from_bach, from_program};
use crate::lines::{self, Heard, Program, hears_bach, sends, until_bach_goes};
use crate::pam::number_of;
use crate::service::ROOT;

const WELL_EVERY_MS: Time = 5_000;
const LOOKS_EVERY_MS: Time = 1_000;
const KEEPS_WITHIN: Duration = Duration::from_secs(1);
const NO_CLOCK: &str = "the clocks of this computer cannot be read";

pub fn guards(bach: OwnedFd) -> io::Result<()> {
    guards_with(bach, from_environment(), Path::new(FOLDER))
}

pub fn guards_with(bach: OwnedFd, greetd: io::Result<Greetd>, keeps_in: &Path) -> io::Result<()> {
    let sessions = listed(&folders(), &programs(), ROOT);
    let keeps = Keeps::at(keeps_in, geteuid().as_raw());
    until_bach_goes(Login::new(bach, greetd, sessions, keeps, &Slept::so_far).serves())
}

struct Told {
    remembers: bool,
    guard: PathBuf,
    last: Option<Last>,
}

struct Login<'a> {
    bach: OwnedFd,
    greetd: io::Result<Greetd>,
    sessions: Vec<Session>,
    unable: Option<String>,
    keeps: Keeps,
    number_of: fn(&CStr) -> Option<u32>,
    clocks: &'a dyn Fn() -> Option<Slept>,
    told: Option<Told>,
    rules: Rules,
    program: Option<Program>,
    name: Secret,
    chosen: Option<usize>,
    note: Option<Slept>,
    over: bool,
}

#[derive(Default)]
struct Ready {
    bach: bool,
    greetd: bool,
    program: bool,
}

impl Login<'_> {
    fn new(
        bach: OwnedFd,
        greetd: io::Result<Greetd>,
        sessions: Result<Vec<Session>, String>,
        keeps: Keeps,
        clocks: &dyn Fn() -> Option<Slept>,
    ) -> Login<'_> {
        let (sessions, unable) = match sessions {
            Ok(sessions) => (sessions, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        Login {
            bach,
            greetd,
            rules: Rules::new(sessions.len()),
            sessions,
            unable,
            keeps,
            number_of,
            clocks,
            told: None,
            program: None,
            name: Secret::empty(),
            chosen: None,
            note: None,
            over: false,
        }
    }

    fn serves(&mut self) -> io::Result<()> {
        let (mut typed, stays) = Secret::new();
        if let Err(error) = stays {
            complains(&format!(
                "a password may get into the swap space for a moment: {error}"
            ));
        }
        let mut well = awake() + WELL_EVERY_MS;
        self.tells("here")?;
        while !self.over {
            let now = awake();
            if now >= well {
                well = now + WELL_EVERY_MS;
                match sends(&self.bach, "well") {
                    Ok(()) | Err(Errno::AGAIN) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            if self.slept() {
                self.sleep_is_over(now)?;
            }
            let acts = self.rules.tick(now);
            self.does(acts, &[])?;
            if self.over {
                break;
            }
            let ready = self.waits(well, now)?;
            if ready.bach {
                if !self.hears_bach()? {
                    return Ok(());
                }
            } else if self.slept() {
                self.sleep_is_over(awake())?;
            } else if ready.greetd {
                self.hears_greetd()?;
            } else if ready.program {
                self.hears_the_program(&mut typed)?;
                typed.wipe();
            }
        }
        Ok(())
    }

    fn slept(&self) -> bool {
        self.note.is_some_and(|note| note.since((self.clocks)()))
    }

    fn sleep_is_over(&mut self, now: Time) -> io::Result<()> {
        if let Some(program) = self.program.take() {
            self.tells(&format!("slept {}", program.number()))?;
        }
        self.is_alone(now)
    }

    fn is_alone(&mut self, now: Time) -> io::Result<()> {
        self.program = None;
        self.note = None;
        if self.unable.is_some() {
            return Ok(());
        }
        let acts = self.rules.nobody_listens(now);
        self.does(acts, &[])
    }

    fn waits(&self, well: Time, now: Time) -> io::Result<Ready> {
        let due = self.rules.due().unwrap_or(Time::MAX).min(well);
        let due = due.saturating_sub(now).clamp(1, LOOKS_EVERY_MS);
        let limit = Timespec {
            tv_sec: i64::try_from(due / 1_000).unwrap_or(1),
            tv_nsec: i64::try_from(due % 1_000 * 1_000_000).unwrap_or(0),
        };
        let greetd = self.greetd.as_ref().ok();
        let hears = self.told.is_some() && (self.unable.is_none() || self.rules.is_waiting());
        let greetd = greetd.filter(|_| hears);
        let others = [
            greetd.map(AsFd::as_fd),
            self.program.as_ref().map(AsFd::as_fd),
        ];
        let mut polled = vec![PollFd::new(&self.bach, PollFlags::IN)];
        for fd in others.iter().flatten() {
            polled.push(PollFd::from_borrowed_fd(*fd, PollFlags::IN));
        }
        match poll(&mut polled, Some(&limit)) {
            Ok(_) => {}
            Err(Errno::INTR) => return Ok(Ready::default()),
            Err(error) => return Err(error.into()),
        }
        let mut spoke = polled.iter().map(|fd| !fd.revents().is_empty());
        let bach = spoke.next().unwrap_or_default();
        let [greetd, program] = others.map(|fd| fd.is_some() && spoke.next().unwrap_or_default());
        Ok(Ready {
            bach,
            greetd,
            program,
        })
    }

    fn tells(&self, message: &str) -> io::Result<()> {
        Ok(sends(&self.bach, message)?)
    }

    fn says(&mut self, word: &str) -> io::Result<()> {
        let told = self.program.as_ref().map(|program| program.is_told(word));
        match told {
            Some(Err(Errno::AGAIN)) => self.breaks("it does not read what the guard says"),
            Some(Err(_)) => self.is_alone(awake()),
            Some(Ok(())) | None => Ok(()),
        }
    }

    fn breaks(&mut self, why: &str) -> io::Result<()> {
        if let Some(program) = self.program.take() {
            self.tells(&format!("broken {} {why}", program.number()))?;
        }
        self.is_alone(awake())
    }

    fn fails(&mut self, why: &str) -> io::Result<()> {
        self.over = true;
        self.tells(&format!("failed {why}"))
    }

    fn does(&mut self, acts: Vec<Act>, typed: &[u8]) -> io::Result<()> {
        for act in acts {
            match act {
                Act::Note => {
                    self.note = (self.clocks)();
                    if self.note.is_none() {
                        return self.fails(NO_CLOCK);
                    }
                }
                Act::Say(word) => self.says(&word.to_string())?,
                Act::Pass(pass) if pass != Pass::Cancel && self.program.is_none() => {
                    self.rules.nothing_was_sent();
                    return self.is_alone(awake());
                }
                Act::Pass(pass) if pass != Pass::Cancel && self.slept() => {
                    self.rules.nothing_was_sent();
                    return self.sleep_is_over(awake());
                }
                Act::Pass(pass) => {
                    if let Err(error) = self.passes(pass, typed) {
                        return self.fails(&format!("greetd does not listen: {error}"));
                    }
                }
                Act::Started => {
                    self.keeps_who_came();
                    self.over = true;
                    self.tells("started")?;
                }
                Act::GiveUp(why) => self.gives_up(why)?,
                Act::Fail(why) => return self.fails(&why),
            }
        }
        Ok(())
    }

    fn gives_up(&mut self, why: String) -> io::Result<()> {
        self.tells(&format!("unable {why}"))?;
        self.unable = Some(why);
        Ok(())
    }

    fn passes(&mut self, pass: Pass, typed: &[u8]) -> io::Result<()> {
        let greetd = match &mut self.greetd {
            Ok(greetd) => greetd,
            Err(error) => return Err(Error::other(error.to_string())),
        };
        match pass {
            Pass::Cancel => {
                self.name.wipe();
                self.chosen = None;
                greetd.sends(Request::Cancel)
            }
            Pass::Name => greetd.sends(Request::Create(self.name.bytes())),
            Pass::Answer => greetd.sends(Request::Answer(typed)),
            Pass::Nothing => greetd.sends(Request::Nothing),
            Pass::Start(choice) => {
                let session = choice.checked_sub(1).and_then(|at| self.sessions.get(at));
                let (Some(session), Some(note), Some(told)) = (session, self.note, &self.told)
                else {
                    return Err(Error::other("nobody chose what to start"));
                };
                self.chosen = Some(choice);
                let what = What::Session(session.clone());
                greetd.sends(Request::Start {
                    command: &what.command(&told.guard, note),
                    told: &what.told(),
                })
            }
        }
    }

    fn keeps_who_came(&self) {
        if self.told.as_ref().is_none_or(|told| !told.remembers) {
            return;
        }
        let session = self.chosen.and_then(|choice| choice.checked_sub(1));
        let session = session.and_then(|at| self.sessions.get(at));
        let name = String::from_utf8(self.name.bytes().to_vec());
        let (Some(session), Ok(name)) = (session, name) else {
            return;
        };
        let (keeps, number_of) = (self.keeps.clone(), self.number_of);
        let session = session.id.clone();
        let (done, is_done) = channel();
        let writer = Builder::new().spawn(move || {
            let user = CString::new(name.as_str()).ok();
            let kept = keeps.writes(&Last {
                user: user.and_then(|name| number_of(&name)),
                name,
                session,
            });
            let _ = done.send(kept);
        });
        let kept = writer.and_then(|_| {
            let kept = is_done.recv_timeout(KEEPS_WITHIN);
            kept.unwrap_or_else(|_| Err(Error::other("it takes too long")))
        });
        if let Err(error) = kept {
            complains(&format!("who logged in last cannot be kept: {error}"));
        }
    }

    fn hears_greetd(&mut self) -> io::Result<()> {
        let said = match &mut self.greetd {
            Ok(greetd) => greetd.hears(),
            Err(_) => return Ok(()),
        };
        match said {
            Ok(Some(said)) => {
                let acts = self.rules.greetd_said(said, awake());
                self.does(acts, &[])
            }
            Ok(None) => Ok(()),
            Err(error) => self.fails(&format!("greetd is gone: {error}")),
        }
    }

    fn hears_the_program(&mut self, typed: &mut Secret) -> io::Result<()> {
        let now = awake();
        let Some(program) = &mut self.program else {
            return Ok(());
        };
        match program.says(typed, now) {
            Ok(Heard::Nothing | Heard::Interrupted) => return Ok(()),
            Ok(Heard::Gone) => return self.is_alone(now),
            Err(why) => return self.breaks(why),
            Ok(Heard::Message) => {}
        }
        let said = match from_program(typed.bytes(), self.sessions.len()) {
            Ok(said) => said,
            Err(why) => return self.breaks(why),
        };
        if self.unable.is_some() {
            return Ok(());
        }
        let (question, fits) = match (said, self.rules.asked()) {
            (FromProgram::Cancel, _) => {
                let acts = self.rules.given_up(now);
                return self.does(acts, &[]);
            }
            (FromProgram::Name(question, _), asked) => (question, asked == Some(Kind::Name)),
            (FromProgram::Answer(question, _), asked) => {
                (question, matches!(asked, Some(Kind::Secret | Kind::Open)))
            }
            (FromProgram::Choose(question, _), asked) => (question, asked == Some(Kind::Session)),
        };
        if !self.rules.is_the_question(question) {
            return Ok(());
        }
        if !fits {
            return self.breaks("it answered a question with the wrong word");
        }
        match said {
            FromProgram::Name(_, name) => {
                let name = name.trim_ascii();
                self.name.filled(|room| {
                    let room = room.get_mut(..name.len()).ok_or(ErrorKind::OutOfMemory)?;
                    room.copy_from_slice(name);
                    Ok::<usize, Error>(name.len())
                })?;
                let acts = self.rules.answered(name.is_empty(), now);
                self.does(acts, &[])
            }
            FromProgram::Answer(_, answer) => {
                let acts = self.rules.answered(answer.is_empty(), now);
                self.does(acts, answer)
            }
            FromProgram::Choose(_, choice) => {
                let acts = self.rules.chosen(choice, now);
                self.does(acts, &[])
            }
            FromProgram::Cancel => Ok(()),
        }
    }

    fn hears_bach(&mut self) -> io::Result<bool> {
        let (message, handle) = match hears_bach(&self.bach)? {
            lines::FromBach::Nothing => return Ok(true),
            lines::FromBach::Gone => return Ok(false),
            lines::FromBach::Message(message, handle) => (message, handle),
        };
        match (from_bach(&message), handle, &self.told) {
            (Some(FromBach::Login { remembers, guard }), None, None) => {
                self.begins(remembers, guard)?;
            }
            (Some(FromBach::Program(number)), Some(line), Some(_)) => {
                self.greets(Program::new(number, line, awake()))?;
            }
            _ => return Err(Error::other("Bach said something the guard does not know")),
        }
        Ok(true)
    }

    fn begins(&mut self, remembers: bool, guard: PathBuf) -> io::Result<()> {
        let last = if remembers {
            self.keeps.reads()
        } else {
            if let Err(error) = self.keeps.forgets() {
                complains(&format!("who logged in last stays on the disk: {error}"));
            }
            None
        };
        if let Some(user) = last.as_ref().and_then(|last| last.user) {
            self.tells(&format!("last {user}"))?;
        }
        self.told = Some(Told {
            remembers,
            guard,
            last,
        });
        let unable = self.unable.take();
        if unable.is_none() || self.greetd.is_ok() {
            self.is_alone(awake())?;
        }
        match unable {
            Some(why) if !self.over => self.gives_up(why),
            _ => Ok(()),
        }
    }

    fn greets(&mut self, program: Program) -> io::Result<()> {
        self.note = None;
        self.program = Some(program);
        let mut words: Vec<String> = (1..)
            .zip(&self.sessions)
            .map(|(number, session): (usize, _)| format!("session {number} {}", session.title))
            .collect();
        if let Some(last) = self.told.as_ref().and_then(|told| told.last.as_ref()) {
            words.push(format!("last {}", last.name));
            let mut sessions = self.sessions.iter();
            if let Some(at) = sessions.position(|session| session.id == last.session) {
                words.push(format!("last-session {}", at + 1));
            }
        }
        words.extend(self.unable.clone().map(|why| Word::Unable(why).to_string()));
        for word in words {
            self.says(&word)?;
        }
        if self.program.is_none() || self.unable.is_some() {
            return Ok(());
        }
        let acts = self.rules.somebody_came(awake());
        self.does(acts, &[])
    }
}

fn complains(what: &str) {
    let _ = writeln!(io::stderr(), "bach-guard: {what}");
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread::{JoinHandle, spawn};

    use super::super::greetd::Said;
    use super::*;
    use crate::lines::tests::{PATIENCE, hands_over, hears, pair};
    use crate::tests::Folder;

    const SUCCESS: &str = r#"{"type":"success"}"#;
    const NO: &str =
        r#"{"type":"error","error_type":"auth_error","description":"pam_authenticate: AUTH_ERR"}"#;
    const PASSWORD: &str =
        r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#;
    const CANCEL: &str = r#"{"type":"cancel_session"}"#;

    struct Stage {
        bach: OwnedFd,
        greetd: UnixStream,
        slept: Arc<AtomicU64>,
        folder: Folder,
        guard: JoinHandle<io::Result<()>>,
        programs: u64,
    }

    fn session(id: &str, title: &str) -> Session {
        let entry = format!("[Desktop Entry]\nName={title}\nExec={id}\n");
        super::super::sessions::from_text(&entry, id).expect("a session")
    }

    fn sessions() -> Vec<Session> {
        vec![
            session("bach", "Bach"),
            session("plasma", "Plasma (Wayland)"),
        ]
    }

    fn keeps(folder: &Folder) -> Keeps {
        Keeps::at(folder.path(), geteuid().as_raw())
    }

    fn last(session: &str) -> Last {
        Last {
            name: "root".to_string(),
            user: Some(0),
            session: session.to_string(),
        }
    }

    fn stage(folder: Folder, sessions: Result<Vec<Session>, String>, word: &str) -> Stage {
        stage_where(folder, sessions, word, number_of)
    }

    fn stage_where(
        folder: Folder,
        sessions: Result<Vec<Session>, String>,
        word: &str,
        number_of: fn(&CStr) -> Option<u32>,
    ) -> Stage {
        let (bach, line) = pair();
        let (greetd, theirs) = UnixStream::pair().expect("a line");
        greetd.set_read_timeout(Some(PATIENCE)).expect("a limit");
        let slept = Arc::new(AtomicU64::new(5_000));
        let (clock, kept) = (Arc::clone(&slept), keeps(&folder));
        let guard = spawn(move || {
            let clocks = || Slept::from_text(&clock.load(Ordering::SeqCst).to_string());
            let greetd = Greetd::over(theirs);
            let mut login = Login::new(line, greetd, sessions, kept, &clocks);
            login.number_of = number_of;
            until_bach_goes(login.serves())
        });
        let stage = Stage {
            bach,
            greetd,
            slept,
            folder,
            guard,
            programs: 0,
        };
        stage.tells_bach("here");
        sends(&stage.bach, &format!("login {word} /x/bach-guard")).expect("room");
        stage
    }

    fn usual() -> Stage {
        stage(Folder::new(), Ok(sessions()), "remembers")
    }

    fn expects(line: &OwnedFd, words: &[&str]) {
        for word in words {
            assert_eq!(hears(line).as_deref(), Some(*word));
        }
    }

    fn says(line: &OwnedFd, words: &[&str]) {
        for word in words {
            sends(line, word).expect("room");
        }
    }

    impl Stage {
        fn tells_bach(&self, message: &str) {
            loop {
                let said = hears(&self.bach).expect("the guard is there");
                if said != "well" {
                    assert_eq!(said, message);
                    return;
                }
            }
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

        fn is_cancelled(&mut self) {
            assert_eq!(self.hears(), CANCEL);
            self.answers(SUCCESS);
        }

        fn program(&mut self) -> OwnedFd {
            self.program_and_the_guards_end().0
        }

        fn program_and_the_guards_end(&mut self) -> (OwnedFd, OwnedFd) {
            let (mine, theirs) = pair();
            self.programs += 1;
            hands_over(&self.bach, &format!("program {}", self.programs), &theirs);
            (mine, theirs)
        }

        fn drawn(&mut self, last: &[&str]) -> OwnedFd {
            let program = self.program();
            expects(&program, &["session 1 Bach", "session 2 Plasma (Wayland)"]);
            expects(&program, last);
            self.is_cancelled();
            program
        }

        fn is_told_a_name(&mut self, program: &OwnedFd, question: u32) {
            says(program, &[&format!("name {question} root")]);
            expects(program, &["checking"]);
            assert_eq!(self.hears(), created("root"));
            self.answers(PASSWORD);
            let next = question + 1;
            expects(program, &[&format!("ask {next} secret Password:")]);
        }

        fn is_told_a_password(&mut self, program: &OwnedFd, question: u32, password: &str) {
            says(program, &[&format!("answer {question} {password}")]);
            expects(program, &["checking"]);
            assert_eq!(self.hears(), answered(password));
        }

        fn sleeps(&self) {
            self.slept.fetch_add(60_000, Ordering::SeqCst);
        }

        fn ends(self) -> io::Result<()> {
            drop(self.bach);
            self.guard.join().expect("no panic")
        }
    }

    fn created(name: &str) -> String {
        format!(r#"{{"type":"create_session","username":"{name}"}}"#)
    }

    fn answered(password: &str) -> String {
        format!(r#"{{"type":"post_auth_message_response","response":"{password}"}}"#)
    }

    #[test]
    fn the_login_of_the_contract_from_start_to_end() {
        let folder = Folder::new();
        keeps(&folder).writes(&last("bach")).expect("kept");
        let mut stage = stage(folder, Ok(sessions()), "remembers");
        stage.tells_bach("last 0");
        let program = stage.drawn(&["last root", "last-session 1"]);
        expects(&program, &["ask 1 name"]);
        stage.is_told_a_name(&program, 1);
        stage.is_told_a_password(&program, 2, "hunter3");
        stage.answers(NO);
        expects(&program, &["wrong The name or the password is not right."]);
        stage.is_cancelled();
        expects(&program, &["ask 3 name"]);
        stage.is_told_a_name(&program, 3);
        stage.is_told_a_password(&program, 4, "hunter2");
        stage.answers(SUCCESS);
        expects(&program, &["ask 5 session"]);
        assert_eq!(keeps(&stage.folder).reads(), Some(last("bach")));
        says(&program, &["choose 5 2"]);
        expects(&program, &["checking"]);
        assert_eq!(
            stage.hears(),
            r#"{"type":"start_session","cmd":["'/x/bach-guard'","--begin","5000","session","plasma"],"env":["XDG_SESSION_TYPE=wayland","XDG_SESSION_DESKTOP=plasma","XDG_CURRENT_DESKTOP=plasma"]}"#
        );
        stage.answers(SUCCESS);
        expects(&program, &["starting"]);
        stage.tells_bach("started");
        assert_eq!(keeps(&stage.folder).reads(), Some(last("plasma")));
        stage.ends().expect("a clean end");
    }

    #[test]
    fn a_late_password_is_never_taken_for_a_name() {
        let mut stage = usual();
        let program = stage.drawn(&[]);
        expects(&program, &["ask 1 name"]);
        stage.is_told_a_name(&program, 1);
        says(&program, &["cancel", "answer 2 hunter2"]);
        stage.is_cancelled();
        expects(&program, &["ask 3 name"]);
        says(
            &program,
            &["answer 2 hunter2", "name 2 hunter2", "choose 1 1"],
        );
        stage.is_told_a_name(&program, 3);
        says(&program, &["answer 4 "]);
        expects(&program, &["ask 5 secret Password:"]);
        stage.is_told_a_password(&program, 5, "hunter2");
        stage.ends().expect("a clean end");
    }

    #[test]
    fn a_program_that_breaks_the_contract_loses_its_line_and_its_login() {
        for (word, why) in [
            ("name 1 a\nb", "it sent a message in the wrong form"),
            ("choose 1 3", "it chose a session that is not on the list"),
            ("choose 1 1", "it answered a question with the wrong word"),
            (
                "answer 1 hunter2",
                "it answered a question with the wrong word",
            ),
            ("unlock", "it said a word that the guard does not know"),
        ] {
            let mut stage = usual();
            let program = stage.drawn(&[]);
            expects(&program, &["ask 1 name"]);
            says(&program, &[word]);
            assert_eq!(hears(&program), None);
            stage.tells_bach(&format!("broken 1 {why}"));
            let program = stage.drawn(&[]);
            expects(&program, &["ask 2 name"]);
            stage.ends().expect("a clean end");
        }
    }

    #[test]
    fn a_program_that_goes_away_leaves_no_half_done_login() {
        let mut stage = usual();
        let program = stage.drawn(&[]);
        expects(&program, &["ask 1 name"]);
        stage.is_told_a_name(&program, 1);
        says(&program, &["answer 2 hunter2"]);
        assert_eq!(stage.hears(), answered("hunter2"));
        drop(program);
        let program = stage.program();
        expects(&program, &["session 1 Bach", "session 2 Plasma (Wayland)"]);
        stage.answers(SUCCESS);
        stage.is_cancelled();
        expects(&program, &["ask 3 name"]);
        stage.ends().expect("a clean end");
    }

    #[test]
    fn what_a_program_answers_while_it_reads_nothing_is_not_passed_on() {
        for asks_for_a_session in [false, true] {
            let mut stage = usual();
            let (program, the_guards_end) = stage.program_and_the_guards_end();
            expects(&program, &["session 1 Bach", "session 2 Plasma (Wayland)"]);
            stage.is_cancelled();
            expects(&program, &["ask 1 name"]);
            stage.is_told_a_name(&program, 1);
            let mut answer = "answer 2 hunter2";
            if asks_for_a_session {
                stage.is_told_a_password(&program, 2, "hunter2");
                stage.answers(SUCCESS);
                expects(&program, &["ask 3 session"]);
                answer = "choose 3 1";
            }
            while sends(&the_guards_end, "says so much").is_ok() {}
            says(&program, &[answer]);
            stage.tells_bach("broken 1 it does not read what the guard says");
            let next = stage.drawn(&[]);
            let question = if asks_for_a_session { 4 } else { 3 };
            expects(&next, &[&format!("ask {question} name")]);
            stage.is_told_a_name(&next, question);
            stage.ends().expect("a clean end");
        }
    }

    #[test]
    fn a_sleep_ends_the_login_even_when_the_answer_is_faster_than_bach() {
        let mut stage = usual();
        let program = stage.drawn(&[]);
        expects(&program, &["ask 1 name"]);
        stage.is_told_a_name(&program, 1);
        stage.sleeps();
        let _ = sends(&program, "answer 2 hunter2");
        stage.tells_bach("slept 1");
        assert_eq!(hears(&program), None);
        let program = stage.drawn(&[]);
        expects(&program, &["ask 3 name"]);
        stage.is_told_a_name(&program, 3);
        stage.is_told_a_password(&program, 4, "hunter2");
        stage.ends().expect("a clean end");
    }

    #[test]
    fn a_sleep_in_the_moment_before_a_word_sends_nothing() {
        let (bach, line) = pair();
        let (mut greetd, theirs) = UnixStream::pair().expect("a line");
        let folder = Folder::new();
        let clocks = || Slept::from_text("70000");
        let mut login = Login::new(
            line,
            Greetd::over(theirs),
            Ok(sessions()),
            keeps(&folder),
            &clocks,
        );
        let (_program, its_line) = pair();
        login.program = Some(Program::new(4, its_line, awake()));
        login.note = Slept::from_text("5000");
        login
            .does(vec![Act::Pass(Pass::Answer)], b"hunter2")
            .expect("cancelled instead");
        assert_eq!(hears(&bach).as_deref(), Some("slept 4"));
        drop(login);
        let mut sent = String::new();
        greetd.read_to_string(&mut sent).expect("a message");
        assert!(
            sent.ends_with(CANCEL) && !sent.contains("hunter2"),
            "{sent:?}"
        );
    }

    #[test]
    fn what_a_program_answers_and_then_is_gone_is_not_passed_on() {
        let password = Said::Question {
            secret: true,
            text: "Password: ".to_string(),
        };
        for (said, answer) in [
            (password, "answer 2 hunter2"),
            (Said::Success, "choose 2 1"),
        ] {
            let (_bach, line) = pair();
            let (mut greetd, theirs) = UnixStream::pair().expect("a line");
            let folder = Folder::new();
            let clocks = || Slept::from_text("5000");
            let mut login = Login::new(
                line,
                Greetd::over(theirs),
                Ok(sessions()),
                keeps(&folder),
                &clocks,
            );
            login.told = Some(Told {
                remembers: true,
                guard: PathBuf::from("/x/bach-guard"),
                last: None,
            });
            let (program, its_line) = pair();
            login
                .greets(Program::new(1, its_line, awake()))
                .expect("told");
            let acts = login.rules.greetd_said(Said::Success, awake());
            login.does(acts, &[]).expect("asked for a name");
            says(&program, &["name 1 root"]);
            let (mut typed, _) = Secret::new();
            login.hears_the_program(&mut typed).expect("a name");
            let acts = login.rules.greetd_said(said, awake());
            login.does(acts, &[]).expect("asked for more");
            assert!(login.rules.is_the_question(2));
            for _ in 0..5 {
                assert!(hears(&program).is_some());
            }
            says(&program, &[answer]);
            rustix::net::shutdown(&program, rustix::net::Shutdown::Both).expect("an end");
            login.hears_the_program(&mut typed).expect("cancelled");
            assert!(login.program.is_none());
            drop(login);
            let mut sent = String::new();
            greetd.read_to_string(&mut sent).expect("messages");
            assert!(sent.contains(&created("root")), "{sent:?}");
            assert!(sent.ends_with(CANCEL), "{sent:?}");
            for never in ["hunter2", "start_session"] {
                assert!(!sent.contains(never), "{sent:?}");
            }
        }
    }

    #[test]
    fn a_session_that_greetd_began_counts_though_its_program_is_gone() {
        let mut stage = usual();
        let program = stage.drawn(&[]);
        expects(&program, &["ask 1 name"]);
        stage.is_told_a_name(&program, 1);
        stage.is_told_a_password(&program, 2, "hunter2");
        stage.answers(SUCCESS);
        expects(&program, &["ask 3 session"]);
        says(&program, &["choose 3 1"]);
        expects(&program, &["checking"]);
        assert!(stage.hears().contains("start_session"));
        drop(program);
        stage.program();
        stage.answers(SUCCESS);
        stage.tells_bach("started");
        assert_eq!(keeps(&stage.folder).reads(), Some(last("bach")));
    }

    #[test]
    fn a_system_that_does_not_say_who_that_was_holds_up_no_session() {
        let never = |_: &CStr| {
            std::thread::sleep(PATIENCE * 6);
            None
        };
        let mut stage = stage_where(Folder::new(), Ok(sessions()), "remembers", never);
        let program = stage.drawn(&[]);
        expects(&program, &["ask 1 name"]);
        stage.is_told_a_name(&program, 1);
        stage.is_told_a_password(&program, 2, "hunter2");
        stage.answers(SUCCESS);
        expects(&program, &["ask 3 session"]);
        says(&program, &["choose 3 1"]);
        assert!(stage.hears().contains("start_session"));
        stage.answers(SUCCESS);
        stage.tells_bach("started");
        assert_eq!(keeps(&stage.folder).reads(), None);
        stage.ends().expect("a clean end");
    }

    #[test]
    fn nobody_is_remembered_when_the_machine_hides_it() {
        let folder = Folder::new();
        keeps(&folder).writes(&last("bach")).expect("kept");
        let mut stage = stage(folder, Ok(sessions()), "forgets");
        let program = stage.drawn(&[]);
        assert_eq!(keeps(&stage.folder).reads(), None);
        expects(&program, &["ask 1 name"]);
        stage.is_told_a_name(&program, 1);
        stage.is_told_a_password(&program, 2, "hunter2");
        stage.answers(SUCCESS);
        expects(&program, &["ask 3 session"]);
        says(&program, &["choose 3 1"]);
        assert!(stage.hears().contains("start_session"));
        stage.answers(SUCCESS);
        stage.tells_bach("started");
        assert_eq!(keeps(&stage.folder).reads(), None);
    }

    #[test]
    fn a_session_that_is_gone_from_the_list_is_not_named() {
        let folder = Folder::new();
        keeps(&folder).writes(&last("sway")).expect("kept");
        let mut stage = stage(folder, Ok(sessions()), "remembers");
        let program = stage.drawn(&["last root"]);
        expects(&program, &["ask 1 name"]);
        stage.ends().expect("a clean end");
    }

    #[test]
    fn a_list_that_cannot_be_read_is_told_to_bach_and_to_every_program() {
        let mut stage = stage(Folder::new(), Err("no folder".to_string()), "remembers");
        stage.tells_bach("unable no folder");
        stage.is_cancelled();
        for _ in 0..2 {
            let program = stage.program();
            expects(&program, &["unable no folder"]);
            says(&program, &["cancel", "name 1 kim"]);
        }
        stage.ends_quietly();
    }

    #[test]
    fn a_list_that_cannot_be_read_is_told_also_without_greetd() {
        let (bach, line) = pair();
        let folder = Folder::new();
        let (greetd, list) = (Err(Error::other("gone")), Err("no folder".to_string()));
        let mut login = Login::new(line, greetd, list, keeps(&folder), &Slept::so_far);
        login.begins(true, PathBuf::from("/x")).expect("told");
        assert_eq!(hears(&bach).as_deref(), Some("unable no folder"));
        assert!(!login.over);
    }

    #[test]
    fn a_greetd_that_is_gone_is_told_to_bach() {
        let stage = usual();
        stage
            .greetd
            .shutdown(std::net::Shutdown::Both)
            .expect("gone");
        let said = loop {
            match hears(&stage.bach).expect("a word") {
                well if well == "well" => {}
                said => break said,
            }
        };
        assert!(said.starts_with("failed greetd "), "{said}");
        stage.ends().expect("a clean end");
    }

    #[test]
    fn what_only_a_broken_bach_would_say_ends_the_guard() {
        for word in ["login remembers /x", "program 1", "lock 1 1"] {
            let mut stage = usual();
            assert_eq!(stage.hears(), CANCEL);
            sends(&stage.bach, word).expect("room");
            assert!(stage.guard.join().expect("no panic").is_err(), "{word}");
        }
    }

    impl Stage {
        fn ends_quietly(mut self) {
            drop(self.bach);
            self.guard.join().expect("no panic").expect("a clean end");
            let mut left = Vec::new();
            let _ = self.greetd.read_to_end(&mut left);
            assert_eq!(left, b"", "greetd was asked something");
        }
    }
}

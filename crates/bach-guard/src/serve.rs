use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::process::{Child, ChildStdout, Command, Stdio};

use bach_secret::Secret;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::{Errno, ioctl_fionbio};
use rustix::process::{Pid, PidfdFlags, pidfd_open};
use rustix::time::{
    ClockId, Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, clock_gettime,
    timerfd_create, timerfd_settime,
};

use crate::answer::{Answer, Listened};
use crate::lines::{self, Heard, Program, hears_bach, sends, until_bach_goes};
use crate::rules::{Act, Rules, Time, Word};
use crate::words::{FromBach, FromProgram, from_bach, from_program};

const WELL_EVERY_MS: Time = 5_000;
const READ_AT_ONCE: usize = 4_096;

struct Check {
    child: Child,
    end: OwnedFd,
    output: Option<ChildStdout>,
    listened: Listened,
}

struct Guard<'a> {
    bach: OwnedFd,
    checker: &'a dyn Fn() -> Command,
    rules: Option<Rules>,
    program: Option<Program>,
    check: Option<Check>,
}

#[derive(Default)]
struct Ready {
    bach: bool,
    program: bool,
    output: bool,
    end: bool,
}

pub fn guards(bach: OwnedFd, checker: &dyn Fn() -> Command) -> io::Result<()> {
    let mut guard = Guard {
        bach,
        checker,
        rules: None,
        program: None,
        check: None,
    };
    let served = guard.serves();
    if let Some(check) = &mut guard.check {
        let _ = check.child.kill();
    }
    until_bach_goes(served)
}

fn boot_time() -> Time {
    let now = clock_gettime(ClockId::Boottime);
    let [seconds, nanoseconds] =
        [now.tv_sec, now.tv_nsec].map(|part| Time::try_from(part).unwrap_or(0));
    seconds * 1_000 + nanoseconds / 1_000_000
}

fn at(time: Time) -> Itimerspec {
    let part = |number: Time| i64::try_from(number).unwrap_or(i64::MAX);
    let zero = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let time = time.max(1);
    Itimerspec {
        it_interval: zero,
        it_value: Timespec {
            tv_sec: part(time / 1_000),
            tv_nsec: part(time % 1_000 * 1_000_000),
        },
    }
}

impl Check {
    fn starts(mut checker: Command, password: &[u8]) -> io::Result<Check> {
        let mut child = checker
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let line = child.stdin.take();
        let output = child.stdout.take();
        let watched = Check::watched(&child, output.as_ref());
        match watched {
            Ok(end) => {
                if let Some(mut line) = line {
                    let _ = line.write_all(password);
                }
                Ok(Check {
                    child,
                    end,
                    output,
                    listened: Listened::default(),
                })
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(error)
            }
        }
    }

    fn watched(child: &Child, output: Option<&ChildStdout>) -> io::Result<OwnedFd> {
        if let Some(output) = output {
            ioctl_fionbio(output, true)?;
        }
        Ok(pidfd_open(Pid::from_child(child), PidfdFlags::empty())?)
    }

    fn reads(&mut self, to_the_end: bool) -> Vec<String> {
        let mut said = Vec::new();
        let mut bytes = [0; READ_AT_ONCE];
        while let Some(output) = &mut self.output {
            match output.read(&mut bytes) {
                Ok(0) => self.output = None,
                Ok(read) => {
                    said.extend(self.listened.hears(bytes.get(..read).unwrap_or_default()));
                    if self.listened.is_broken() {
                        self.output = None;
                        let _ = self.child.kill();
                    } else if !to_the_end {
                        break;
                    }
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(_) => self.output = None,
            }
        }
        said
    }
}

impl Guard<'_> {
    fn serves(&mut self) -> io::Result<()> {
        let timer = timerfd_create(TimerfdClockId::Boottime, TimerfdFlags::CLOEXEC)?;
        let (mut typed, stays) = Secret::new();
        if let Err(error) = stays {
            let _ = writeln!(
                io::stderr(),
                "bach-guard: a password may get into the swap space for a moment: {error}"
            );
        }
        let mut well = boot_time() + WELL_EVERY_MS;
        self.tells("here")?;
        loop {
            let now = boot_time();
            if now >= well {
                well = now + WELL_EVERY_MS;
                match sends(&self.bach, "well") {
                    Ok(()) | Err(Errno::AGAIN) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            let due = self.rules.as_ref().and_then(Rules::due);
            if due.is_some_and(|due| now >= due) {
                self.throws_away_what_waits(&mut typed)?;
                let acts = self.rules.as_mut().map(|rules| rules.tick(now));
                self.does(acts.unwrap_or_default(), &[])?;
            }
            let due = self.rules.as_ref().and_then(Rules::due);
            let next = due.map_or(well, |due| due.min(well));
            timerfd_settime(&timer, TimerfdTimerFlags::ABSTIME, &at(next))?;
            let ready = self.waits(timer.as_fd())?;
            if ready.bach {
                if self.hears_bach(&mut typed)? {
                    continue;
                }
                return Ok(());
            }
            if ready.output || ready.end {
                self.hears_the_checker(ready.end)?;
            }
            if ready.program {
                self.hears_the_program(&mut typed, true)?;
                typed.wipe();
            }
        }
    }

    fn waits(&self, timer: BorrowedFd<'_>) -> io::Result<Ready> {
        let nothing = timer;
        let program = self.program.as_ref().map(|program| program.as_fd());
        let check = self.check.as_ref();
        let output = check.and_then(|check| check.output.as_ref().map(AsFd::as_fd));
        let end = check.map(|check| check.end.as_fd());
        let mut polled = [Some(self.bach.as_fd()), Some(timer), program, output, end]
            .map(|fd| PollFd::from_borrowed_fd(fd.unwrap_or(nothing), PollFlags::IN));
        match poll(&mut polled, None) {
            Ok(_) => {}
            Err(Errno::INTR) => return Ok(Ready::default()),
            Err(error) => return Err(error.into()),
        }
        let [bach, _, program_said, output_said, end_said] = polled.map(|fd| fd.revents());
        let some = |fd: Option<BorrowedFd<'_>>, flags: PollFlags| fd.is_some() && !flags.is_empty();
        Ok(Ready {
            bach: !bach.is_empty(),
            program: some(program, program_said),
            output: some(output, output_said),
            end: some(end, end_said),
        })
    }

    fn tells(&self, message: &str) -> io::Result<()> {
        Ok(sends(&self.bach, message)?)
    }

    fn says(&mut self, word: &Word) -> io::Result<()> {
        let Some(program) = &self.program else {
            return Ok(());
        };
        match program.is_told(&word.to_string()) {
            Err(Errno::AGAIN) => self.breaks("it does not read what the guard says"),
            _ => Ok(()),
        }
    }

    fn breaks(&mut self, why: &str) -> io::Result<()> {
        match self.program.take() {
            Some(program) => self.tells(&format!("broken {} {why}", program.number())),
            None => Ok(()),
        }
    }

    fn does(&mut self, acts: Vec<Act>, password: &[u8]) -> io::Result<()> {
        for act in acts {
            match act {
                Act::Keep(note) => self.tells(&format!("note {note}"))?,
                Act::Open { lock, sleep } => self.tells(&format!("yes password {lock} {sleep}"))?,
                Act::Say(word) => self.says(&word)?,
                Act::EndCheck => {
                    if let Some(check) = &mut self.check {
                        let _ = check.child.kill();
                    }
                }
                Act::Check => match Check::starts((self.checker)(), password) {
                    Ok(check) => self.check = Some(check),
                    Err(error) => {
                        self.ended(Answer::Unable(format!("the check cannot start: {error}")))?;
                    }
                },
            }
        }
        Ok(())
    }

    fn ended(&mut self, answer: Answer) -> io::Result<()> {
        let Some(rules) = &mut self.rules else {
            return Ok(());
        };
        let acts = rules.check_ended(answer, boot_time());
        self.does(acts, &[])
    }

    fn hears_the_checker(&mut self, ended: bool) -> io::Result<()> {
        let Some(check) = &mut self.check else {
            return Ok(());
        };
        for text in check.reads(ended) {
            self.says(&Word::Says(text))?;
        }
        if !ended {
            return Ok(());
        }
        let Some(mut check) = self.check.take() else {
            return Ok(());
        };
        let well = check.child.wait().is_ok_and(|status| status.success());
        self.ended(check.listened.ended(well))
    }

    fn throws_away_what_waits(&mut self, typed: &mut Secret) -> io::Result<()> {
        while self.hears_the_program(typed, false)? {}
        typed.wipe();
        Ok(())
    }

    fn hears_the_program(&mut self, typed: &mut Secret, counts: bool) -> io::Result<bool> {
        let Some(program) = &mut self.program else {
            return Ok(false);
        };
        let now = boot_time();
        match program.says(typed, now) {
            Ok(Heard::Nothing) => return Ok(false),
            Ok(Heard::Interrupted) => {}
            Ok(Heard::Gone) => {
                self.program = None;
                return Ok(false);
            }
            Err(why) => self.breaks(why)?,
            Ok(Heard::Message) => match from_program(typed.bytes()) {
                Err(why) => self.breaks(why)?,
                Ok(FromProgram::Password(password)) if counts => {
                    let acts = self.rules.as_mut().map(|rules| rules.password(now));
                    self.does(acts.unwrap_or_default(), password)?;
                }
                Ok(_) => {}
            },
        }
        Ok(true)
    }

    fn hears_bach(&mut self, typed: &mut Secret) -> io::Result<bool> {
        let (message, handle) = match hears_bach(&self.bach)? {
            lines::FromBach::Nothing => return Ok(true),
            lines::FromBach::Gone => return Ok(false),
            lines::FromBach::Message(message, handle) => (message, handle),
        };
        let now = boot_time();
        let said = from_bach(&message);
        let acts = match (said, handle, &mut self.rules) {
            (Some(FromBach::Lock { lock, sleep, note }), None, rules @ None) => rules
                .insert(Rules::new(lock, sleep, note, now))
                .follows(note),
            (Some(FromBach::Program(number)), Some(line), Some(_)) => {
                self.program = Some(Program::new(number, line, now));
                self.throws_away_what_waits(typed)?;
                let acts = self.rules.as_ref().map(|rules| rules.program_came(now));
                acts.unwrap_or_default()
            }
            (Some(FromBach::Sleeps(sleep)), None, Some(_)) => {
                self.throws_away_what_waits(typed)?;
                let acts = self.rules.as_mut().map(|rules| rules.sleeps(sleep));
                acts.unwrap_or_default()
            }
            _ => {
                return Err(io::Error::other(
                    "Bach said something the guard does not know",
                ));
            }
        };
        self.does(acts, &[])?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::thread::{self, JoinHandle, sleep};
    use std::time::{Duration, Instant};

    use rustix::process::test_kill_process;

    use super::*;
    use crate::lines::tests::{PATIENCE, hands_over, hears, pair};
    use crate::rules::Note;
    use crate::tests::Folder;
    use crate::words::MESSAGE;

    fn hears_until(line: &OwnedFd, last: &str) {
        let begun = Instant::now();
        loop {
            let said = hears(line).expect("the guard keeps the line open");
            if said == last {
                return;
            }
            assert!(
                begun.elapsed() < PATIENCE,
                "`{last}` never came, but `{said}`"
            );
        }
    }

    fn waits_until(line: &OwnedFd, until: Time, longest: u64) {
        let said = hears(line).expect("the guard keeps the line open");
        if said != "ask" {
            let left = until.saturating_sub(boot_time()).div_ceil(1_000);
            let mut waits = (left..=longest).map(|seconds| format!("wait {seconds}"));
            assert!(waits.any(|wait| wait == said), "{said}");
            expects(line, &["ask"]);
        }
        assert!(boot_time() >= until, "asked too early after `{said}`");
    }

    struct Stage {
        bach: OwnedFd,
        guard: Option<JoinHandle<io::Result<()>>>,
        folder: Folder,
        programs: u64,
    }

    impl Stage {
        fn new(script: &str, note: &str) -> Stage {
            let folder = Folder::new();
            let path = folder.path().join("checker");
            fs::write(&path, script).expect("a stand-in checker");
            let marks = folder.path().join("marks");
            let (bach, theirs) = pair();
            let guard = thread::spawn(move || {
                guards(theirs, &|| {
                    let mut checker = Command::new("sh");
                    checker.arg(&path).env("MARKS", &marks);
                    checker
                })
            });
            let stage = Stage {
                bach,
                guard: Some(guard),
                folder,
                programs: 0,
            };
            assert_eq!(hears(&stage.bach).as_deref(), Some("here"));
            stage.tells(format!("lock 7 1 {note}").trim());
            stage
        }

        fn tells(&self, message: &str) {
            sends(&self.bach, message).expect("room in the line");
        }

        fn program(&mut self) -> OwnedFd {
            self.program_that_says(&[])
        }

        fn program_that_says(&mut self, words: &[&str]) -> OwnedFd {
            let (mine, theirs) = pair();
            for word in words {
                sends(&mine, word).expect("said");
            }
            self.programs += 1;
            hands_over(&self.bach, &format!("program {}", self.programs), &theirs);
            mine
        }

        fn bach_hears(&self) -> String {
            loop {
                let said = hears(&self.bach).expect("the guard is there");
                if said != "well" {
                    return said;
                }
            }
        }

        fn note(&self) -> Note {
            let said = self.bach_hears();
            let note = said.strip_prefix("note ").expect("a note");
            Note::read(note).unwrap_or_else(|| panic!("{said}"))
        }

        fn marks(&self) -> String {
            fs::read_to_string(self.folder.path().join("marks")).unwrap_or_default()
        }

        fn mark(&self) -> String {
            let begun = Instant::now();
            loop {
                let marks = self.marks();
                if marks.ends_with('\n') {
                    return marks.trim().to_string();
                }
                assert!(begun.elapsed() < PATIENCE, "the checker left no mark");
                sleep(Duration::from_millis(2));
            }
        }

        fn ends(mut self) {
            let guard = self.guard.take().expect("a guard");
            drop(self.bach);
            guard.join().expect("no panic").expect("a clean end");
        }
    }

    fn expects(line: &OwnedFd, words: &[&str]) {
        for word in words {
            assert_eq!(hears(line).as_deref(), Some(*word));
        }
    }

    fn is_gone(process: &str) {
        let process = Pid::from_raw(process.parse().expect("a number")).expect("a process");
        let begun = Instant::now();
        while test_kill_process(process).is_ok()
            && !fs::read_to_string(format!("/proc/{}/stat", process.as_raw_nonzero()))
                .is_ok_and(|stat| stat.contains(") Z "))
        {
            assert!(begun.elapsed() < PATIENCE, "the checker stays");
            sleep(Duration::from_millis(2));
        }
    }

    const KNOWS_A_WORD: &str =
        "read -r word; echo says Hello; [ \"$word\" = 'right one' ] && echo yes || echo no";

    #[test]
    fn a_wrong_password_a_wait_and_the_right_one() {
        let mut stage = Stage::new(KNOWS_A_WORD, "");
        let program = stage.program();
        waits_until(&program, 0, 0);
        sends(&program, "empty 0").expect("said");
        sends(&program, "typing").expect("said");
        sends(&program, "password wrong one").expect("said");
        sends(&program, "empty 4711").expect("said");
        expects(&program, &["checking"]);
        let before = stage.note();
        assert_eq!((before.wrong, before.checking), (1, true));
        expects(&program, &["says Hello", "wrong 1", "wait 2"]);
        let after = stage.note();
        assert_eq!((after.wrong, after.checking), (1, false));
        sends(&program, "password right one").expect("said");
        expects(&program, &["ask"]);
        assert!(boot_time() >= after.until);

        sends(&program, "password right one").expect("said");
        expects(&program, &["checking", "says Hello"]);
        assert_eq!(stage.note().wrong, 2);
        assert_eq!(stage.note().wrong, 1);
        assert_eq!(stage.bach_hears(), "yes password 7 1");
        stage.ends();
    }

    fn asked(script: &str) -> (Stage, OwnedFd) {
        let mut stage = Stage::new(script, "");
        let program = stage.program();
        waits_until(&program, 0, 0);
        (stage, program)
    }

    #[test]
    fn only_a_clean_yes_opens() {
        for script in [
            "echo no",
            "true",
            "echo yes; echo yes",
            "echo yes; echo no",
            "echo garbage",
            "echo garbage; echo yes",
            "printf yes",
            "echo yes; exit 1",
            "echo yes; kill -9 $$",
            "echo yes; kill -SEGV $$",
            "yes says",
            "yes",
            "cat /dev/zero",
            "echo unable no file",
        ] {
            let (stage, program) = asked(script);
            sends(&program, "password any").expect("said");
            assert!(stage.note().checking, "{script}");
            let after = stage.note();
            assert_eq!((after.wrong, after.checking), (1, false), "{script}");
            expects(&program, &["checking"]);
            hears_until(&program, "wait 2");
            drop(program);
            stage.ends();
        }
    }

    const ALONE: &str = "BACH_GUARD_TEST_ALONE";
    const TELLS_ALL_IT_HAS: &str = "(cat; echo; for one in /proc/$$/fd/*; do echo \"${one##*/} $(readlink $one)\"; done) >\"$MARKS.part\"; mv \"$MARKS.part\" \"$MARKS\"; echo yes";

    fn told_and_given(marks: &str) -> (&str, Vec<(u32, &str)>) {
        let (told, given) = marks.split_once('\n').expect("a first line");
        let mut given: Vec<(u32, &str)> = given
            .lines()
            .map(|line| {
                let (number, what) = line.split_once(' ').expect("a number and what it is");
                let what = what.strip_suffix(" (deleted)").unwrap_or(what);
                (number.parse().expect("a number"), what)
            })
            .collect();
        given.sort_unstable();
        (told, given)
    }

    fn told_by_any_child(script: &str) -> String {
        let folder = Folder::new();
        let (path, marks) = (folder.path().join("checker"), folder.path().join("marks"));
        fs::write(&path, script).expect("a script");
        let mut child = Command::new("sh")
            .arg(&path)
            .env("MARKS", &marks)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("a child");
        drop(child.stdin.take());
        assert!(child.wait().expect("an end").success());
        let told = fs::read_to_string(&marks).expect("its marks");
        told.replace(&folder.path().display().to_string(), "")
    }

    #[test]
    fn a_checker_is_told_the_password_and_nothing_else() {
        let this = "serve::tests::a_checker_is_told_the_password_and_nothing_else";
        if std::env::var_os(ALONE).is_none() {
            let alone = Command::new(std::env::current_exe().expect("this program"))
                .args([this, "--exact"])
                .env(ALONE, "yes")
                .output()
                .expect("this test in a process of its own");
            let said = String::from_utf8_lossy(&alone.stdout);
            assert!(
                alone.status.success() && said.contains("1 passed"),
                "{said}"
            );
            return;
        }
        let any_child = told_by_any_child(TELLS_ALL_IT_HAS);
        let (stage, program) = asked(TELLS_ALL_IT_HAS);
        sends(&program, "password  zwei  Wörter ").expect("said");
        stage.note();
        stage.note();
        assert_eq!(stage.bach_hears(), "yes password 7 1");
        stage.mark();
        let folder = stage.folder.path().display().to_string();
        let checker = stage.marks().replace(&folder, "");
        stage.ends();

        let (told, given) = told_and_given(&checker);
        assert_eq!(told, " zwei  Wörter ");
        let [(0, input), (1, output), (2, "/dev/null"), more @ ..] = given.as_slice() else {
            panic!("other handles than these three first: {given:?}");
        };
        assert!(input.starts_with("pipe:") && output.starts_with("pipe:"));
        assert_ne!(input, output);
        let (_, any) = told_and_given(&any_child);
        assert_eq!(Some(more), any.get(3..), "more than any other child has");
    }

    const HANGS: &str = "echo $$ >\"$MARKS\"; echo yes; exec sleep 60";

    #[test]
    fn a_sleep_ends_the_check_and_so_does_the_end_of_the_guard() {
        let (stage, program) = asked(HANGS);
        sends(&program, "password any").expect("said");
        let checker = stage.mark();
        stage.tells("sleeps 2");
        is_gone(&checker);
        assert!(stage.note().checking);
        assert_eq!(stage.note().wrong, 1);
        expects(
            &program,
            &[
                "checking",
                "says That did not work. Try again.",
                "wrong 1",
                "wait 2",
                "ask",
            ],
        );
        fs::remove_file(stage.folder.path().join("marks")).expect("the mark");
        sends(&program, "password any").expect("said");
        let checker = stage.mark();
        stage.ends();
        is_gone(&checker);
    }

    const TELLS_THE_WORD: &str = "(cat; echo) >>\"$MARKS\"; echo yes";

    fn with_waiting_words(
        until: Time,
        asks: bool,
        from_program: &[&str],
        from_bach: &[&str],
    ) -> (Stage, OwnedFd) {
        let folder = Folder::new();
        let marks = folder.path().join("marks");
        let (bach, theirs) = pair();
        let (program, line) = pair();
        for word in from_program {
            sends(&program, word).expect("said");
        }
        for word in from_bach {
            sends(&bach, word).expect("said");
        }
        let guard = thread::spawn(move || {
            let note = Note {
                wrong: 5,
                until,
                checking: false,
            };
            let mut rules = Rules::new(7, 1, note, boot_time());
            if asks {
                rules.tick(until);
            }
            let checker = || {
                let mut checker = Command::new("sh");
                checker.args(["-c", TELLS_THE_WORD]).env("MARKS", &marks);
                checker
            };
            Guard {
                bach: theirs,
                checker: &checker,
                rules: Some(rules),
                program: Some(Program::new(1, line, boot_time())),
                check: None,
            }
            .serves()
        });
        let stage = Stage {
            bach,
            guard: Some(guard),
            folder,
            programs: 1,
        };
        assert_eq!(hears(&stage.bach).as_deref(), Some("here"));
        (stage, program)
    }

    fn only_the_next_one_counts(stage: Stage, program: &OwnedFd, sleep: u64) {
        sends(program, "password any").expect("said");
        expects(program, &["checking"]);
        assert_eq!((stage.note().wrong, stage.note().wrong), (6, 5));
        assert_eq!(stage.bach_hears(), format!("yes password 7 {sleep}"));
        assert_eq!(stage.marks(), "any\n");
        stage.ends();
    }

    #[test]
    fn what_waits_when_the_wait_is_over_was_sent_too_early() {
        let early = ["typing", "password early", "empty 1", "password early"];
        let (stage, program) = with_waiting_words(boot_time(), false, &early, &[]);
        expects(&program, &["ask"]);
        only_the_next_one_counts(stage, &program, 1);
    }

    #[test]
    fn a_password_that_was_sent_before_a_sleep_is_not_checked_after_it() {
        let sent = ["typing", "password before", "empty 1"];
        let (stage, program) = with_waiting_words(boot_time(), true, &sent, &["sleeps 2"]);
        expects(&program, &["ask"]);
        only_the_next_one_counts(stage, &program, 2);
    }

    #[test]
    fn a_sleep_that_bach_told_counts_before_an_answer_that_is_there_as_well() {
        let (bach, theirs) = pair();
        let mut stage = Stage {
            bach,
            guard: None,
            folder: Folder::new(),
            programs: 0,
        };
        let program = stage.program();
        stage.tells("sleeps 2");
        let mut rules = Rules::new(7, 1, Note::default(), boot_time());
        rules.tick(boot_time());
        rules.password(boot_time());
        let mut checker = Command::new("sh");
        checker.args(["-c", "echo yes"]);
        let check = Check::starts(checker, b"any").expect("a checker");
        poll(&mut [PollFd::new(&check.end, PollFlags::IN)], None).expect("its end");
        let before = boot_time();
        stage.guard = Some(thread::spawn(move || {
            Guard {
                bach: theirs,
                checker: &|| Command::new("true"),
                rules: Some(rules),
                program: None,
                check: Some(check),
            }
            .serves()
        }));
        assert_eq!(stage.bach_hears(), "here");
        let note = stage.note();
        assert_eq!((note.wrong, note.checking), (1, false));
        assert!((before + 2_000..=boot_time() + 2_000).contains(&note.until));
        let again = "says That did not work. Try again.";
        expects(&program, &["checking", again, "wrong 1", "wait 2"]);
        stage.ends();
    }

    #[test]
    fn what_a_program_sends_before_its_line_reaches_the_guard_is_not_checked() {
        let (mut stage, _first) = asked(TELLS_THE_WORD);
        let program = stage.program_that_says(&["typing", "password early"]);
        expects(&program, &["ask"]);
        sends(&program, "password any").expect("said");
        expects(&program, &["checking"]);
        assert_eq!((stage.note().wrong, stage.note().wrong), (1, 0));
        assert_eq!(stage.bach_hears(), "yes password 7 1");
        assert_eq!(stage.marks(), "any\n");
        stage.ends();
    }

    #[test]
    fn a_program_that_fills_its_line_loses_it_before_it_is_asked() {
        let flood = ["typing"; 101];
        let (stage, program) = with_waiting_words(boot_time(), false, &flood, &[]);
        assert!(stage.bach_hears().contains("more than 100"));
        assert_eq!(hears(&program), None);
        stage.ends();
    }

    #[test]
    fn a_new_program_takes_the_place_of_the_one_before_while_a_check_goes_on() {
        let (mut stage, first) =
            asked("read -r word; while [ ! -e \"$MARKS\" ]; do sleep 0.01; done; echo yes");
        sends(&first, "password any").expect("said");
        expects(&first, &["checking"]);
        let second = stage.program();
        assert_eq!(hears(&first), None);
        expects(&second, &["checking"]);
        fs::write(stage.folder.path().join("marks"), "").expect("a mark");
        stage.note();
        stage.note();
        assert_eq!(stage.bach_hears(), "yes password 7 1");
        expects(&second, &["ask"]);
        stage.ends();
    }

    #[test]
    fn a_new_guard_waits_what_is_left() {
        let until = boot_time() + 1_500;
        let mut stage = Stage::new(TELLS_THE_WORD, &format!("5 {until} waiting"));
        let program = stage.program_that_says(&["password early"]);
        expects(&program, &["wrong 5"]);
        waits_until(&program, until, 2);
        only_the_next_one_counts(stage, &program, 1);
    }

    #[test]
    fn a_new_guard_checks_nothing_that_is_sent_while_it_waits() {
        let until = boot_time() + 60_000;
        let mut stage = Stage::new(TELLS_THE_WORD, &format!("5 {until} waiting"));
        let program = stage.program();
        expects(&program, &["wrong 5"]);
        assert!(hears(&program).is_some_and(|said| said.starts_with("wait ")));
        sends(&program, "password any").expect("said");
        sends(&program, "nonsense").expect("said");
        assert!(stage.bach_hears().starts_with("broken 1 "));
        assert_eq!(hears(&program), None);
        assert_eq!(stage.marks(), "");
        stage.ends();
    }

    #[test]
    fn a_new_guard_tells_bach_the_wait_that_follows_a_check_nobody_finished() {
        let begun = boot_time();
        let stage = Stage::new("echo yes", &format!("5 {} checking", begun + 9));
        let note = stage.note();
        assert_eq!((note.wrong, note.checking), (5, false));
        assert!((begun + 30_000..=boot_time() + 30_000).contains(&note.until));
        stage.ends();
    }

    #[test]
    fn a_program_that_breaks_the_contract_loses_its_line() {
        for (message, why) in [
            (String::new(), "does not know"),
            ("hunter2".to_string(), "does not know"),
            ("password ".to_string(), "wrong form"),
            (format!("password {}", "x".repeat(512)), "wrong form"),
            (format!("password {}", "x".repeat(MESSAGE)), "too long"),
            (format!("password {}", "x".repeat(9_000)), "too long"),
        ] {
            let (mut stage, program) = asked("echo yes");
            sends(&program, &message).expect("said");
            let said = stage.bach_hears();
            assert!(said.starts_with("broken 1 "), "{said}");
            assert!(said.contains(why), "{message}: {said}");
            assert!(!said.contains("hunter2"), "{said}");
            assert_eq!(hears(&program), None);
            let next = stage.program();
            expects(&next, &["ask"]);
            stage.ends();
        }
    }

    #[test]
    fn a_program_that_floods_or_does_not_read_loses_its_line() {
        let (stage, program) = asked("echo yes");
        for _ in 0..150 {
            if sends(&program, "typing").is_err() {
                break;
            }
        }
        assert!(stage.bach_hears().contains("more than 100"));
        assert_eq!(hears(&program), None);
        stage.ends();
    }

    #[test]
    fn a_program_that_goes_away_harms_nobody() {
        let (mut stage, program) = asked("echo no");
        let before = boot_time();
        sends(&program, "password any").expect("said");
        drop(program);
        assert_eq!(stage.note().wrong, 1);
        let after = stage.note();
        assert_eq!(after.wrong, 1);
        assert!((before + 2_000..=boot_time() + 2_000).contains(&after.until));
        let next = stage.program();
        expects(&next, &["wrong 1"]);
        waits_until(&next, after.until, 2);
        stage.ends();
    }

    #[test]
    fn a_checker_that_is_not_there_is_told() {
        let (bach, theirs) = pair();
        let guard = thread::spawn(move || guards(theirs, &|| Command::new("/nobody/is/here")));
        let mut stage = Stage {
            bach,
            guard: Some(guard),
            folder: Folder::new(),
            programs: 0,
        };
        assert_eq!(stage.bach_hears(), "here");
        stage.tells("lock 7 1");
        let program = stage.program();
        hears_until(&program, "ask");
        sends(&program, "password any").expect("said");
        expects(&program, &["checking"]);
        assert!(hears(&program).is_some_and(|said| said.starts_with("unable the check cannot")));
        expects(&program, &["wait 2"]);
        stage.ends();
    }

    #[test]
    fn what_only_a_broken_bach_would_say_ends_the_guard() {
        for messages in [
            &["program 1"][..],
            &["sleeps 2"],
            &["nonsense"],
            &["lock 1 1", "lock 1 1"],
            &["lock 1 1", "program 1"],
        ] {
            let (bach, theirs) = pair();
            let guard = thread::spawn(move || guards(theirs, &|| Command::new("true")));
            for message in messages {
                sends(&bach, message).expect("said");
            }
            assert!(guard.join().expect("no panic").is_err(), "{messages:?}");
        }
    }
}

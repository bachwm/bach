use std::ffi::CString;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use bach_secret::Secret;
use rustix::io::fcntl_dupfd_cloexec;
use rustix::process::{
    DumpableBehavior, Signal, getpid, getuid, kill_process, set_dumpable_behavior,
    set_parent_process_death_signal,
};
use rustix::stdio::{dup2_stderr, dup2_stdin, dup2_stdout};

use crate::answer::{Answer, shown};
use crate::pam::{self, Told};
use crate::service::{self, FOLDERS, ROOT};

const LONGEST_LIFE: Duration = Duration::from_secs(35);
const FIRST_FREE: i32 = 3;

pub struct Asked {
    pub service: CString,
    pub user: CString,
    pub needs: Vec<String>,
}

impl Asked {
    pub fn about(service: &str) -> Result<Asked, String> {
        if !service::is_a_name(service) {
            return Err(format!("`{service}` is not the name of a PAM service"));
        }
        let needs = service::checks_by_itself(&FOLDERS.map(Path::new), service, ROOT)?;
        let user = pam::name_of(getuid().as_raw());
        Ok(Asked {
            service: CString::new(service)
                .map_err(|_| "the service's name holds a zero byte".to_string())?,
            user: user.ok_or("this system does not know the person's name")?,
            needs,
        })
    }
}

pub fn one(service: &str) -> ExitCode {
    let answered = alone(io::stdout()).and_then(|mut line| {
        let answer = answer(service, &mut |text| {
            let text = shown(text);
            if !text.is_empty() {
                let _ = writeln!(line, "says {text}");
            }
        });
        match answer {
            Answer::Yes => writeln!(line, "yes"),
            Answer::Unable(why) => writeln!(line, "unable {}", shown(&why)),
            Answer::No | Answer::Broken => writeln!(line, "no"),
        }
    });
    match answered {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

pub fn alone(line: impl AsFd) -> io::Result<File> {
    set_parent_process_death_signal(Some(Signal::KILL))?;
    set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
    ends_after(LONGEST_LIFE)?;
    let line = File::from(fcntl_dupfd_cloexec(line, FIRST_FREE)?);
    dup2_stdout(nothing()?)?;
    dup2_stderr(nothing()?)?;
    Ok(line)
}

fn ends_after(limit: Duration) -> io::Result<()> {
    thread::Builder::new().spawn(move || {
        thread::sleep(limit);
        let _ = kill_process(getpid(), Signal::KILL);
    })?;
    Ok(())
}

pub fn nothing() -> io::Result<File> {
    File::options().read(true).write(true).open("/dev/null")
}

fn answer(service: &str, says: &mut dyn FnMut(&str)) -> Answer {
    let password = match Secret::read_from(io::stdin()) {
        Ok(password) => password,
        Err(why) => return Answer::Unable(why),
    };
    if let Err(error) = nothing().and_then(|nothing| Ok(dup2_stdin(nothing)?)) {
        return Answer::Unable(format!("the line of the password stays open: {error}"));
    }
    let asked = match Asked::about(service) {
        Ok(asked) => asked,
        Err(why) => return Answer::Unable(why),
    };
    match pam::asks(&asked.service, &asked.user, &password, says) {
        Told::Yes => Answer::Yes,
        Told::No => Answer::No,
        Told::YesUnasked => Answer::Unable(format!(
            "the PAM service `{service}` lets everyone in without a password"
        )),
        Told::Trouble(why) => Answer::Unable(pam_says(&why)),
    }
}

pub fn pam_says(why: &str) -> String {
    format!("PAM says: {why}")
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;
    use std::process::Command;
    use std::time::Instant;

    use super::*;

    #[test]
    fn a_check_that_hangs_ends_itself() {
        const CHILD: &str = "BACH_GUARD_TEST_HANGS";
        if std::env::var_os(CHILD).is_some() {
            ends_after(Duration::from_millis(50)).expect("a thread");
            thread::sleep(Duration::from_secs(60));
            return;
        }
        let begun = Instant::now();
        let ended = Command::new(std::env::current_exe().expect("this program"))
            .args(["--exact", "check::tests::a_check_that_hangs_ends_itself"])
            .env(CHILD, "yes")
            .output()
            .expect("this program runs");
        assert_eq!(ended.status.signal(), Some(9));
        assert!(begun.elapsed() < Duration::from_secs(30));
    }
}

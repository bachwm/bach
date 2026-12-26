use std::io::{self, Error, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use super::sessions::{self, Session};
use super::slept::Slept;
use crate::service::ROOT;

pub const BEGIN: &str = "--begin";
pub const BEGUN: &str = "--begun";
pub const SESSION: &str = "session";
pub const SHELL: &str = "shell";
const SLEPT: &str = "BACH_LOGIN_SLEPT";
const LAST_RESORT: &str = "/bin/sh";
const PROFILE: &str =
    "[ -f /etc/profile ] && . /etc/profile; [ -f \"$HOME/.profile\" ] && . \"$HOME/.profile\"; ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Session(Session),
    Shell,
}

impl What {
    pub fn command(&self, guard: &Path, note: Slept) -> Vec<String> {
        let mut command = vec![quoted(guard), BEGIN.to_string(), note.text()];
        command.extend(self.words());
        command
    }

    pub fn told(&self) -> Vec<String> {
        match self {
            What::Session(session) => session.told(),
            What::Shell => vec!["XDG_SESSION_TYPE=tty".to_string()],
        }
    }

    fn words(&self) -> Vec<String> {
        match self {
            What::Session(session) => vec![SESSION.to_string(), session.id.clone()],
            What::Shell => vec![SHELL.to_string()],
        }
    }
}

pub fn this_program() -> io::Result<PathBuf> {
    let path = std::env::current_exe()?.into_os_string();
    let path = path
        .into_string()
        .map_err(|_| Error::other("the path of bach-guard is no text"))?;
    let path = path.strip_suffix(" (deleted)").unwrap_or(&path);
    Ok(PathBuf::from(path))
}

pub fn begins(note: &str, what: &[&str]) -> ExitCode {
    fails(
        this_program()
            .and_then(|guard| Ok((guard, checked(note, what)?)))
            .map(|(guard, _)| {
                let words = [BEGUN, note].into_iter().chain(what.iter().copied());
                let words: Vec<&str> = words.collect();
                let line = format!("{PROFILE}exec {} {}", quoted(&guard), words.join(" "));
                Command::new("/bin/sh").args(["-c", &line]).exec()
            }),
    )
}

pub fn begun(note: &str, what: &[&str]) -> ExitCode {
    fails(checked(note, what).map(|what| {
        let is_told = matches!(what, What::Session(_)).then_some((SLEPT, note));
        let words = match what {
            What::Session(session) => session.command,
            What::Shell => {
                let shell = std::env::var("SHELL").ok();
                let shell = shell.filter(|shell| shell.starts_with('/'));
                vec![shell.unwrap_or_else(|| LAST_RESORT.to_string())]
            }
        };
        match words.split_first() {
            Some((program, more)) => Command::new(program).args(more).envs(is_told).exec(),
            None => Error::other("this session names no program"),
        }
    }))
}

fn fails(ended: io::Result<Error>) -> ExitCode {
    let (Ok(error) | Err(error)) = ended;
    let _ = writeln!(
        io::stderr(),
        "bach-guard: the session does not begin: {error}"
    );
    ExitCode::FAILURE
}

fn checked(note: &str, what: &[&str]) -> io::Result<What> {
    let named = |id: &str| sessions::named(&sessions::folders(), ROOT, id);
    found(note, what, &Slept::so_far, &named)
}

fn found(
    note: &str,
    what: &[&str],
    clocks: &dyn Fn() -> Option<Slept>,
    named: &dyn Fn(&str) -> Result<Session, String>,
) -> io::Result<What> {
    let note = Slept::from_text(note).ok_or_else(|| Error::other("the note is broken"))?;
    let stayed_awake = || {
        let slept = note.since(clocks());
        let why = "the computer slept after the password was given";
        (!slept).then_some(()).ok_or_else(|| Error::other(why))
    };
    stayed_awake()?;
    let what = match what {
        [SHELL] => What::Shell,
        [SESSION, id] => What::Session(named(id).map_err(Error::other)?),
        _ => return Err(Error::other("nobody said which session")),
    };
    stayed_awake()?;
    Ok(what)
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_shell_reads_the_command_as_it_was_meant() {
        let note = Slept::from_text("70").expect("a note");
        let command = What::Shell.command(Path::new("/opt/it's $HOME/bach-guard"), note);
        assert_eq!(command[1..], ["--begin", "70", "shell"]);
        let line = format!("printf '%s|' {}", command.join(" "));
        let said = Command::new("sh").args(["-c", &line]).output();
        assert_eq!(
            String::from_utf8_lossy(&said.expect("a shell").stdout),
            "/opt/it's $HOME/bach-guard|--begin|70|shell|"
        );
    }

    #[test]
    fn a_sleep_while_the_session_is_looked_up_counts_too() {
        for (sleeps, begins) in [(false, true), (true, false)] {
            let slept = Cell::new("70");
            let what = found(
                "70",
                &[SESSION, "bach"],
                &|| Slept::from_text(slept.get()),
                &|id| {
                    if sleeps {
                        slept.set("90000");
                    }
                    let entry = "[Desktop Entry]\nExec=bach";
                    sessions::from_text(entry, id).ok_or_else(String::new)
                },
            );
            assert_eq!(what.is_ok(), begins);
        }
    }

    #[test]
    fn nothing_begins_after_a_sleep_or_without_a_choice() {
        let now = Slept::so_far().expect("a note").text();
        assert_eq!(checked(&now, &[SHELL]).ok(), Some(What::Shell));
        for (note, what) in [
            ("999999999999", &[SHELL][..]),
            ("", &[SHELL]),
            ("x", &[SHELL]),
            (&now, &[]),
            (&now, &["bash"]),
            (&now, &[SHELL, "more"]),
            (&now, &[SESSION]),
            (&now, &[SESSION, "../../tmp/x"]),
        ] {
            assert!(checked(note, what).is_err(), "{note} {what:?}");
        }
    }
}

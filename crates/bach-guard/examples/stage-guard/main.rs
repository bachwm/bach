mod greetd;

use std::io::{self, Error, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, ExitCode};
use std::thread;
use std::time::Duration;

use rustix::net::{SendFlags, send};

const CHECK: &str = "--check";
const STAGE: &str = "BACH_LOGIN_STAGE";
const MOST: u64 = 4_096;

struct Told {
    says: &'static [&'static str],
    after_ms: u64,
    ends: &'static str,
}

fn main() -> ExitCode {
    let word = std::env::args().nth(1);
    let done = match word.as_deref() {
        Some("--lock") => bach_guard::guards_the_lock(&checker),
        Some("--look") => send(io::stdin(), b"ready", SendFlags::NOSIGNAL)
            .map(|_| ())
            .map_err(Error::from),
        Some("--login") => guards_the_login(),
        Some(CHECK) => checks(io::stdin(), io::stdout(), thread::sleep),
        _ => Err(Error::other(
            "the guard of the stages that `cargo xtask lock-stage` and `cargo xtask login-stage` open",
        )),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "stage-guard: {error}");
            ExitCode::FAILURE
        }
    }
}

fn guards_the_login() -> io::Result<()> {
    let folder = std::env::var_os(STAGE)
        .ok_or_else(|| Error::other("only a stage starts this guard, and says its folder"))?;
    let (greetd, stands_in) = UnixStream::pair()?;
    let answers = move || greetd::answers(stands_in, thread::sleep);
    thread::Builder::new().spawn(answers)?;
    bach_guard::guards_a_staged_login(greetd, Path::new(&folder))
}

fn checker() -> Command {
    let mut checker = Command::new("/proc/self/exe");
    checker.env_clear().arg(CHECK);
    checker
}

fn told(password: &[u8]) -> Told {
    let (says, after_ms, ends): (&[&str], u64, &str) = match password {
        b"bach" => (&[], 300, "yes"),
        b"slow" => (&[], 5_000, "yes"),
        b"talk" => (
            &[
                "Your password runs out in 3 days",
                "The office is closed tomorrow",
            ],
            13_000,
            "yes",
        ),
        b"broken" => (&[], 300, "unable the stage was asked to fail"),
        _ => (&[], 1_000, "no"),
    };
    Told {
        says,
        after_ms,
        ends,
    }
}

fn checks(from: impl Read, mut to: impl Write, waits: impl FnOnce(Duration)) -> io::Result<()> {
    let mut password = Vec::new();
    from.take(MOST).read_to_end(&mut password)?;
    let told = told(&password);
    for text in told.says {
        writeln!(to, "says {text}")?;
    }
    waits(Duration::from_millis(told.after_ms));
    writeln!(to, "{}", told.ends)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(password: &str) -> (String, u128) {
        let (mut said, mut waited) = (Vec::new(), 0);
        checks(password.as_bytes(), &mut said, |time| {
            waited = time.as_millis();
        })
        .expect("a check");
        (String::from_utf8(said).expect("text"), waited)
    }

    #[test]
    fn one_word_is_right_and_others_show_what_can_happen() {
        assert_eq!(checked("bach"), ("yes\n".to_string(), 300));
        assert_eq!(checked("slow"), ("yes\n".to_string(), 5_000));
        let (said, _) = checked("talk");
        assert_eq!(said.matches("says ").count(), 2);
        assert!(said.ends_with("\nyes\n"));
        assert!(checked("broken").0.starts_with("unable "));
        for wrong in ["", "Bach", "bach ", "bachbach"] {
            assert_eq!(checked(wrong), ("no\n".to_string(), 1_000), "{wrong}");
        }
    }
}

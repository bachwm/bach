use std::fs::File;
use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

const ACCOUNTS: &str = "/etc/passwd";
const LARGEST_LIST: u64 = 16 * 1024 * 1024;
const PASSWD: &str = "/usr/bin/passwd";
const LONGEST_ANSWER: u64 = 4096;
const ANSWERS_WITHIN: Duration = Duration::from_secs(3);
const NONE_HERE: &str = "this account has no password on this computer";
const SWITCHED_OFF: &str = "the password of this account is switched off";
const CANNOT_TELL: &str = "it is not known whether this account has a password on this computer";

#[derive(Debug, PartialEq, Eq)]
pub enum Password {
    Set,
    Missing(&'static str),
    Unknown(String),
}

pub fn password_of(name: &[u8], user: u32) -> Password {
    let list = File::open(ACCOUNTS).and_then(|file| all_of(file, LARGEST_LIST));
    judged(name, user, list, || {
        asks(Command::new(PASSWD).arg("-S"), ANSWERS_WITHIN)
    })
}

fn judged(
    name: &[u8],
    user: u32,
    list: io::Result<Vec<u8>>,
    asks: impl FnOnce() -> io::Result<Vec<u8>>,
) -> Password {
    let list = match list {
        Ok(list) => list,
        Err(error) => return cannot_tell(&format!("{ACCOUNTS} cannot be read: {error}")),
    };
    if !is_in(&list, name, user) {
        return Password::Missing(NONE_HERE);
    }
    let said = match asks() {
        Ok(said) => said,
        Err(error) => return cannot_tell(&format!("`{PASSWD} -S`: {error}")),
    };
    let mut words = said
        .split(u8::is_ascii_whitespace)
        .filter(|word| !word.is_empty());
    match (words.next(), words.next(), words.next()) {
        (Some(said), Some(b"P" | b"PS"), Some(_)) if said == name => Password::Set,
        (Some(said), Some(b"NP"), _) if said == name => Password::Missing(NONE_HERE),
        (Some(said), Some(b"L" | b"LK"), _) if said == name => Password::Missing(SWITCHED_OFF),
        _ => cannot_tell(&format!("`{PASSWD} -S` does not say it")),
    }
}

fn cannot_tell(why: &str) -> Password {
    Password::Unknown(format!("{CANNOT_TELL}: {why}"))
}

fn is_in(list: &[u8], name: &[u8], user: u32) -> bool {
    let user = user.to_string();
    list.split(|byte| *byte == b'\n').any(|line| {
        let mut fields = line.split(|byte| *byte == b':');
        fields.next() == Some(name) && fields.nth(1) == Some(user.as_bytes())
    })
}

fn asks(command: &mut Command, within: Duration) -> io::Result<Vec<u8>> {
    let mut asked = command
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let says = asked.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let (tells, told) = channel();
    thread::Builder::new().spawn(move || {
        let _ = tells.send(all_of(says, LONGEST_ANSWER));
    })?;
    let Ok(answer) = told.recv_timeout(within) else {
        let _ = asked.kill();
        return Err(io::ErrorKind::TimedOut.into());
    };
    answer
}

fn all_of(from: impl Read, most: u64) -> io::Result<Vec<u8>> {
    let mut all = Vec::new();
    from.take(most + 1).read_to_end(&mut all)?;
    if all.len() as u64 > most {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    const LIST: &[u8] = b"root:x:0:0::/root:/bin/sh\nada:x:1000:1000:Ada:/home/ada:/bin/sh\n";

    fn told(list: io::Result<&[u8]>, said: io::Result<&str>) -> Password {
        judged(b"ada", 1000, list.map(<[u8]>::to_vec), || {
            said.map(|said| said.as_bytes().to_vec())
        })
    }

    fn is_not_known(told: Password) {
        let Password::Unknown(why) = told else {
            panic!("{told:?}");
        };
        assert!(why.starts_with(CANNOT_TELL), "{why}");
    }

    #[test]
    fn an_account_of_this_computer_with_a_password_is_known() {
        for said in [
            "ada P 2026-12-19 0 99999 7 -1\n",
            "ada PS 2026-12-19 0 99999 7 -1 (Password set, SHA512 crypt.)\n",
        ] {
            assert_eq!(told(Ok(LIST), Ok(said)), Password::Set, "{said}");
        }
    }

    #[test]
    fn an_account_without_a_password_or_with_one_that_is_switched_off_is_told() {
        for (said, why) in [
            ("ada NP 2026-12-19 0 99999 7 -1\n", NONE_HERE),
            ("ada L 2026-12-19 0 99999 7 -1\n", SWITCHED_OFF),
            ("ada LK 2026-12-19 0 99999 7 -1\n", SWITCHED_OFF),
        ] {
            assert_eq!(told(Ok(LIST), Ok(said)), Password::Missing(why), "{said}");
        }
    }

    #[test]
    fn an_account_from_elsewhere_is_told_without_asking_passwd() {
        for list in [
            "",
            "adam:x:1000:1000::/home/adam:/bin/sh\n",
            "ada:x:1001:1000::/home/ada:/bin/sh\n",
            "ada:x:10001000::/home/ada:/bin/sh\n",
            "ada\n",
        ] {
            let told = judged(b"ada", 1000, Ok(list.into()), || {
                panic!("nobody has to be asked")
            });
            assert_eq!(told, Password::Missing(NONE_HERE), "{list}");
        }
    }

    #[test]
    fn what_cannot_be_found_out_is_said_and_never_taken_for_a_password() {
        let missing = || io::Error::from(io::ErrorKind::NotFound);
        for said in [
            "",
            "ada\n",
            "ada P\n",
            "ada p 2026-12-19\n",
            "ada PX 2026-12-19\n",
            "bob P 2026-12-19\n",
            "bob NP 2026-12-19\n",
        ] {
            is_not_known(told(Ok(LIST), Ok(said)));
        }
        for told in [
            told(Err(missing()), Ok("ada P 2026-12-19\n")),
            told(Ok(LIST), Err(missing())),
        ] {
            is_not_known(told);
        }
    }

    #[test]
    fn a_program_that_hangs_or_says_too_much_is_no_answer() {
        let sh = |script: &str, within: Duration| {
            asks(Command::new("/bin/sh").args(["-c", script]), within)
        };
        let long = Duration::from_secs(30);
        assert_eq!(sh("echo ada P $LC_ALL", long).expect("text"), b"ada P C\n");
        assert_eq!(sh("cat", long).expect("an empty input"), b"");
        let too_much = sh("head -c 5000 /dev/zero", long).expect_err("too much");
        assert_eq!(too_much.kind(), io::ErrorKind::FileTooLarge);
        let begun = Instant::now();
        let late = sh("exec sleep 60", Duration::from_millis(50)).expect_err("a hang");
        assert_eq!(late.kind(), io::ErrorKind::TimedOut);
        assert!(begun.elapsed() < Duration::from_secs(30));
    }
}

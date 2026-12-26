#[cfg(test)]
mod checker {
    use std::fs::read_link;
    use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
    use std::process::{Command, Output, Stdio};
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    use rustix::process::getuid;

    const GUARD: &str = env!("CARGO_BIN_EXE_bach-guard");

    fn checks(service: &str, password: &[u8]) -> Output {
        let mut checker = Command::new(GUARD)
            .args(["--check", service])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the checker starts");
        let mut typed = checker.stdin.take().expect("its password line");
        let _ = typed.write_all(password);
        drop(typed);
        checker.wait_with_output().expect("the checker ends")
    }

    fn unable(service: &str, password: &[u8], why: &str) {
        let ended = checks(service, password);
        let said = String::from_utf8_lossy(&ended.stdout).into_owned();
        assert!(ended.status.success(), "{:?}", ended.status);
        assert_eq!(said.lines().count(), 1, "{said}");
        assert!(said.starts_with("unable "), "{said}");
        assert!(said.contains(why), "{said}");
        assert!(ended.stderr.is_empty());
    }

    #[test]
    fn no_password_or_none_that_can_be_one_is_no_yes() {
        unable("bach-lock", b"", "no password came");
        unable("bach-lock", &[b'x'; 512], "at most 511 bytes");
        unable("bach-lock", &[b'x'; 100_000], "at most 511 bytes");
        unable("bach-lock", b"a\0b", "no zero byte");
    }

    #[test]
    fn a_service_that_is_not_there_is_not_asked() {
        unable("bach-is-not-there", b"word", "no service file");
        for name in ["../shadow", "Other", ""] {
            unable(name, b"word", "not the name of a PAM service");
        }
    }

    #[test]
    fn without_a_service_it_only_says_what_it_is() {
        for words in [&[][..], &["--check"], &["--check", "a", "b"], &["a"]] {
            let ended = Command::new(GUARD)
                .args(words)
                .output()
                .expect("the guard runs");
            assert_eq!(ended.status.code(), Some(2));
            assert!(ended.stdout.is_empty());
        }
    }

    #[test]
    fn it_ends_with_the_one_that_started_it_and_shows_nobody_its_memory() {
        let mut starter = Command::new("sh")
            .args([
                "-c",
                "exec 3<&0; \"$0\" --check bach-lock <&3 & echo $!; wait",
            ])
            .arg(GUARD)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("a shell");
        let typed = starter.stdin.take().expect("the password's line");
        let mut said = BufReader::new(starter.stdout.take().expect("the answer's line"));
        let mut checker = String::new();
        said.read_line(&mut checker).expect("the checker's number");
        let output = format!("/proc/{}/fd/1", checker.trim());
        let begun = Instant::now();
        loop {
            match read_link(&output) {
                Err(error) if error.kind() == ErrorKind::PermissionDenied => break,
                Ok(path) if getuid().is_root() && path.ends_with("null") => break,
                _ => assert!(
                    begun.elapsed() < Duration::from_secs(20),
                    "still open to all"
                ),
            }
            sleep(Duration::from_millis(10));
        }

        starter.kill().expect("the shell goes");
        starter.wait().expect("the shell is gone");

        let killed = Instant::now();
        let mut rest = Vec::new();
        said.read_to_end(&mut rest).expect("the end of its line");
        assert!(killed.elapsed() < Duration::from_secs(20), "it stayed");
        assert!(rest.is_empty());
        drop(typed);
    }
}

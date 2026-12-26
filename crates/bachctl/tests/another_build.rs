#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, ErrorKind, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, Instant};

    use bach_status::Status;

    const REFUSED: &str = "refused: bachctl output does not know `glow`\nend of answer\n";
    const UNKNOWN: &str = "Bach does not know this request\nend of answer\n";

    fn asker(listener: &UnixListener) -> UnixStream {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    return stream;
                }
                Err(error) => assert_eq!(error.kind(), ErrorKind::WouldBlock),
            }
            assert!(Instant::now() < until, "bachctl sent no further request");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn said(socket: &Path, answers: [String; 2]) -> (Option<i32>, String) {
        let _ = std::fs::remove_file(socket);
        let listener = UnixListener::bind(socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let bach = thread::spawn(move || {
            answers.map(|answer| {
                let mut stream = asker(&listener);
                let mut asked = String::new();
                BufReader::new(&stream).read_line(&mut asked).unwrap();
                stream.write_all(answer.as_bytes()).unwrap();
                asked
            })
        });
        let output = Command::new(env!("CARGO_BIN_EXE_bachctl"))
            .args(["screens", "off", "--socket"])
            .arg(socket)
            .output()
            .unwrap();
        assert_eq!(bach.join().unwrap(), ["screens off\n", "status\n"]);
        let said = String::from_utf8(output.stderr).unwrap();
        (output.status.code(), said)
    }

    #[test]
    fn a_status_that_cannot_be_read_is_asked_for_once_and_answered_by_the_advice_once() {
        let folder = std::env::temp_dir().join(format!("bachctl-once-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let bach = thread::spawn(move || {
            let mut stream = asker(&listener);
            let mut asked = String::new();
            BufReader::new(&stream).read_line(&mut asked).unwrap();
            stream
                .write_all(b"bach status\nsession: active\nend of status\n")
                .unwrap();
            (asked, listener)
        });
        let output = Command::new(env!("CARGO_BIN_EXE_bachctl"))
            .args(["status", "--socket"])
            .arg(&socket)
            .output()
            .unwrap();
        let (asked, listener) = bach.join().unwrap();
        assert_eq!(asked, "status\n");
        assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
        let said = String::from_utf8(output.stderr).unwrap();
        assert_eq!(said.matches("is of another version").count(), 1, "{said}");
        assert_eq!(output.stdout, b"");
        assert_eq!(output.status.code(), Some(1));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn what_a_bach_of_another_build_refuses_is_followed_by_the_advice() {
        let folder = std::env::temp_dir().join(format!("bachctl-builds-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach.sock");
        let own = bach_version::line();
        let of = |version: &str| {
            let version = version.to_string();
            let runs = Status {
                version,
                ..Status::default()
            };
            runs.told()
        };
        let older = "bach status\nsession: active\nend of status\n".to_string();
        let advice = "leave Bach and start it again";
        for refusal in [REFUSED, UNKNOWN] {
            for (status, runs, ours) in [
                (
                    of("0.0.9 (commit abcdef0)"),
                    "0.0.9 (commit abcdef0)",
                    own.as_str(),
                ),
                (older.clone(), "is of another version", ""),
            ] {
                let (code, said) = said(&socket, [refusal.to_string(), status]);
                assert_eq!(code, Some(1));
                assert!(said.contains(runs) && said.contains(ours), "{said}");
                assert!(said.contains(advice), "{said}");
            }
            let (code, said) = said(&socket, [refusal.to_string(), of(&own)]);
            assert_eq!(code, Some(1));
            assert!(!said.contains(advice), "{said}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

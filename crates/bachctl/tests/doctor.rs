#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use bach_status::{Chosen, Drawing, LockProgram, LockStatus, Prepared, Status};

    const OF_ANOTHER_BACH: &str =
        "bach status\ndrawing: the GPU (Mesa)\nlock: degraded: `my-lock` is gone\nend of status\n";
    const OTHER: &str = "warning      Bach goes by other settings for the lock than config.kdl has";
    const ASKED: &str = "Bach asked nobody whether the next lock would work";
    const STILL_GONE: &str = "problem      lock: open; `bachctl lock` locks it, but its lock program `my-lock` would fail, because it is still gone";
    const SLOWLY: &str =
        "bachctl: Bach asks whether the next lock would work; that can take up to 45 seconds\n";

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("bachctl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn doctor(folder: &Path, more: &[&str]) -> (Output, String) {
        bachctl(folder, &[&["doctor"], more].concat())
    }

    fn bachctl(folder: &Path, words: &[&str]) -> (Output, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_bachctl"))
            .args(words)
            .env_clear()
            .env("HOME", folder)
            .env("PATH", folder)
            .env("XDG_RUNTIME_DIR", folder)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout.clone()).unwrap();
        (output, text)
    }

    fn status(folder: &Path, my_lock: &str) -> String {
        let program = folder.join("my-lock");
        std::fs::write(&program, "#!/bin/sh\n").unwrap();
        let may_run = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&program, may_run).unwrap();
        let status = Status {
            version: bach_version::line(),
            card_passed_over: None,
            other_cards: Vec::new(),
            drawing: Some(Drawing {
                chosen: Chosen::Gpu("Mesa".to_string()),
                by_the_cpu: 0,
            }),
            wayland: Some(("wayland-7".to_string(), 1)),
            main_loop: Some((0, Duration::ZERO)),
            black_box: Some(("/s/bach".to_string(), 0)),
            lock_line: Some(format!(
                "lock {{ program {program:?}; contract \"guarded 1\" }}"
            )),
            locker: Some(LockStatus {
                program: Some(LockProgram::Named("my-lock".to_string())),
                prepared: Some(Prepared::Misfits(my_lock.to_string())),
                ..LockStatus::default()
            }),
            ..Status::default()
        };
        status.told()
    }

    fn answering(folder: &Path) -> Arc<Mutex<Vec<String>>> {
        answering_after(folder, Duration::ZERO)
    }

    fn answering_after(folder: &Path, checks_for: Duration) -> Arc<Mutex<Vec<String>>> {
        let checked = format!("{ASKED}\n{}", status(folder, "is still gone"));
        answering_with(folder, checks_for, status(folder, "is gone"), checked)
    }

    fn answering_with(
        folder: &Path,
        checks_for: Duration,
        status: String,
        check: String,
    ) -> Arc<Mutex<Vec<String>>> {
        let listener = UnixListener::bind(folder.join("bach-wayland-7.sock")).unwrap();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let hears = heard.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut asked = String::new();
                if !BufReader::new(&stream)
                    .read_line(&mut asked)
                    .is_ok_and(|read| read > 0)
                {
                    continue;
                }
                hears.lock().unwrap().push(asked.trim_end().to_string());
                let answer = match asked.as_str() {
                    "status\n" => status.clone(),
                    "lock check\n" => {
                        std::thread::sleep(checks_for);
                        format!("{check}end of answer\n")
                    }
                    _ => continue,
                };
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        heard
    }

    #[test]
    fn the_doctor_finds_the_running_bach_and_who_it_is() {
        let folder = folder("doctor-runs");
        let heard = answering(&folder);
        let (output, text) = doctor(&folder, &[]);
        let runs = format!(
            "Bach runs as process {} and answers; what troubles it stands in the groups below",
            std::process::id()
        );
        assert!(text.contains(&runs), "{text}");
        assert!(text.contains("Bach draws with the GPU (Mesa)"), "{text}");
        assert!(text.contains(STILL_GONE), "{text}");
        assert!(!text.contains("is not installed, so a locked"), "{text}");
        assert!(text.contains(OTHER), "{text}");
        assert!(!text.contains("whether the next lock would work"), "{text}");
        assert!(!output.status.success());
        assert_eq!(output.stderr, b"");
        assert_eq!(*heard.lock().unwrap(), ["status", "lock check"]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn what_a_bach_of_another_version_tells_is_not_known_and_never_fine() {
        let folder = folder("lock-check-another");
        let another = OF_ANOTHER_BACH.to_string();
        let heard = answering_with(&folder, Duration::ZERO, another, String::new());
        let (output, text) = bachctl(&folder, &["lock", "check"]);
        assert!(
            !text.contains("`my-lock`") && !text.contains("Nothing speaks against the next lock"),
            "{text}"
        );
        let mut fine = text.lines().filter(|line| line.starts_with("  ok"));
        assert!(
            fine.all(|line| line.contains("after the next login")),
            "{text}"
        );
        let why = "the Bach that runs is of another version than this bachctl, so its answer cannot be read; save your work, leave Bach and start it again";
        let not_known = format!("\nIt is not known whether the next lock would work: {why}\n");
        assert!(text.contains(&not_known), "{text}");
        assert!(!output.status.success());
        assert_eq!(*heard.lock().unwrap(), ["status"]);
        let (output, text) = doctor(&folder, &[]);
        assert!(
            text.contains(&format!(
                "process {} and does not say how it stands",
                std::process::id()
            )),
            "{text}"
        );
        assert!(text.contains(why), "{text}");
        let not_known = format!("whether the next lock would work: {why}");
        assert!(text.contains(&not_known), "{text}");
        assert!(!output.status.success());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_lock_is_checked_by_the_bach_that_runs_and_a_slow_answer_is_waited_for() {
        let folder = folder("lock-check");
        let heard = answering_after(&folder, Duration::from_millis(1300));
        let (output, text) = bachctl(&folder, &["lock", "check"]);
        assert!(text.starts_with("Lock and idle\n"), "{text}");
        assert!(text.contains(STILL_GONE), "{text}");
        assert!(text.contains(OTHER), "{text}");
        let ends = ["problem above is", "problems above are"].map(|what| {
            format!("\n\n{ASKED}.\nDo not rely on the lock before the {what} repaired.\n")
        });
        assert!(ends.iter().any(|end| text.ends_with(end)), "{text}");
        assert!(!output.status.success());
        assert_eq!(String::from_utf8(output.stderr).unwrap(), SLOWLY);
        assert_eq!(*heard.lock().unwrap(), ["status", "lock check"]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_stale_socket_of_the_display_does_not_hide_the_bach_that_runs() {
        let folder = folder("doctor-stale");
        drop(UnixListener::bind(folder.join("bach-wayland-1.sock")).unwrap());
        answering(&folder);
        let output = Command::new(env!("CARGO_BIN_EXE_bachctl"))
            .arg("doctor")
            .env_clear()
            .env("HOME", &folder)
            .env("PATH", &folder)
            .env("XDG_RUNTIME_DIR", &folder)
            .env("WAYLAND_DISPLAY", "wayland-1")
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("Bach runs as process"), "{text}");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_socket_that_nobody_holds_means_that_no_bach_runs() {
        let folder = folder("doctor-none");
        let socket = folder.join("bach-wayland-7.sock");
        drop(UnixListener::bind(&socket).unwrap());
        let (_, text) = doctor(&folder, &[]);
        assert!(text.contains("no Bach runs now"), "{text}");
        let (_, text) = doctor(&folder, &["--socket", socket.to_str().unwrap()]);
        assert!(text.contains("cannot reach"), "{text}");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_report_is_shown_and_saved_and_a_new_issue_opens_where_there_is_a_browser() {
        const LINK: &str = "\nhttps://github.com/bachwm/bach/issues/new?template=bug.md\n";
        let folder = folder("doctor-report");
        let told = |display: &str| {
            let output = Command::new(env!("CARGO_BIN_EXE_bachctl"))
                .args(["doctor", "report"])
                .env_clear()
                .env("HOME", &folder)
                .env("PATH", &folder)
                .env("XDG_RUNTIME_DIR", &folder)
                .env("WAYLAND_DISPLAY", display)
                .output()
                .unwrap();
            let text = String::from_utf8(output.stdout).unwrap();
            (output.status.success(), text)
        };
        let (done, text) = told("wayland-7");
        let file = folder.join("bach-report.txt");
        assert!(done, "{text}");
        assert!(text.starts_with(&std::fs::read_to_string(&file).unwrap()));
        assert!(text.contains(file.to_str().unwrap()), "{text}");
        assert!(
            text.contains("Open this link") && text.ends_with(LINK),
            "{text}"
        );
        std::os::unix::fs::symlink("/bin/true", folder.join("xdg-open")).unwrap();
        let (_, text) = told("");
        assert!(text.contains("Open this link"), "{text}");
        let (_, text) = told("wayland-7");
        assert!(
            text.contains("opens in your browser") && text.ends_with(LINK),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&folder);
        let (done, text) = told("");
        assert!(!done && text.contains("could not be saved"), "{text}");
        assert!(
            text.starts_with("Bach report\n") && text.ends_with(LINK),
            "{text}"
        );
    }
}

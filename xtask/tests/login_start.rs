#[cfg(test)]
mod tests {
    use std::fs::{self, File, Permissions};
    use std::io::{Read, Write};
    use std::os::fd::OwnedFd;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use rustix::fs::{Mode, OFlags, fcntl_setfl, open};
    use rustix::process::{Pid, Signal, kill_process};
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    use rustix::termios::{LocalModes, tcgetattr};

    const PATIENCE: Duration = Duration::from_secs(20);
    const SHELLS: [&str; 2] = ["sh", "bash"];
    const DRAWN: &str = "bach --login";
    const TEXT: &str = "bach-guard --login --text";
    const FIVE_TEXTS: [&str; 9] = [
        TEXT, "sleep 1", TEXT, "sleep 2", TEXT, "sleep 4", TEXT, "sleep 8", TEXT,
    ];
    const RM: &str = "exec /usr/bin/rm \"$@\"";
    const KEPT: &str = "/var/lib/bach-login/greetd";
    const NOTE: &str = r#"note() { echo "$*" >>"$NOTES"; }"#;
    const STAYS: &str = "trap 'note told' TERM\nnote here\nwhile :; do /bin/sleep 0.02; done";
    const ENDS: &str =
        "trap 'note told; exit 1' TERM\nnote here\nwhile :; do /bin/sleep 0.02; done";

    struct Login {
        folder: PathBuf,
        console: File,
        theirs: OwnedFd,
        script: Child,
        shown: String,
    }

    impl Drop for Login {
        fn drop(&mut self) {
            let _ = self.script.kill();
            let _ = self.script.wait();
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    fn writes(at: &Path, text: &str) {
        fs::write(at, format!("#!/bin/sh\n{NOTE}\n{text}\n")).unwrap();
        fs::set_permissions(at, Permissions::from_mode(0o755)).unwrap();
    }

    fn a_console() -> (File, OwnedFd) {
        let flags = OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC;
        let ours = openpt(flags).unwrap();
        grantpt(&ours).unwrap();
        unlockpt(&ours).unwrap();
        fcntl_setfl(&ours, OFlags::NONBLOCK).unwrap();
        let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
        let theirs = open(ptsname(&ours, Vec::new()).unwrap(), flags, Mode::empty()).unwrap();
        (File::from(ours), theirs)
    }

    impl Login {
        fn new(shell: &str, name: &str, bach: &str, text_login: &str) -> Self {
            Self::with(shell, name, (bach, text_login), &[], &[])
        }

        fn with(
            shell: &str,
            name: &str,
            (bach, text): (&str, &str),
            tools: &[(&str, &str)],
            told: &[&str],
        ) -> Self {
            let folder = format!("bach login {shell}-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(folder.join("bin")).unwrap();
            let script = folder.join("bach-login-start");
            let ours = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../share/login/bach-login-start"
            );
            let kept = folder.join("state/greetd");
            let ours = fs::read_to_string(ours).unwrap();
            assert_eq!(ours.matches(KEPT).count(), 1);
            fs::write(
                &script,
                ours.replace(KEPT, &format!("'{}'", kept.display())),
            )
            .unwrap();
            for (name, does) in [("bach", bach), ("bach-guard", text)] {
                writes(&folder.join(name), &format!("note {name} \"$@\"\n{does}"));
            }
            let usual = [("sleep", "note sleep $1"), ("logger", "")];
            for (name, does) in usual.iter().chain(tools) {
                writes(&folder.join("bin").join(name), does);
            }
            let (console, theirs) = a_console();
            let path = format!("{}:/usr/bin:/bin", folder.join("bin").display());
            let end = || Stdio::from(theirs.try_clone().unwrap());
            let script = Command::new("env")
                .args(["--default-signal=HUP", "setsid", "--ctty", shell])
                .arg(script)
                .args(told)
                .env("PATH", path)
                .env("NOTES", folder.join("notes"))
                .stdin(end())
                .stdout(end())
                .stderr(end())
                .spawn()
                .unwrap();
            Self {
                folder,
                console,
                theirs,
                script,
                shown: String::new(),
            }
        }

        fn until(&mut self, what: &str, mut holds: impl FnMut(&mut Self) -> bool) {
            let from = Instant::now();
            loop {
                let mut read = [0; 4096];
                if let Ok(read_now) = self.console.read(&mut read) {
                    self.shown += &String::from_utf8_lossy(&read[..read_now]);
                }
                if holds(self) {
                    return;
                }
                let notes = self.notes();
                let shown = &self.shown;
                assert!(from.elapsed() < PATIENCE, "{what}: {notes:?} {shown:?}");
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        fn notes(&self) -> Vec<String> {
            let notes = fs::read_to_string(self.folder.join("notes")).unwrap_or_default();
            notes.lines().map(String::from).collect()
        }

        fn is_asked_to_press_enter(&mut self, time: usize) {
            self.until("it says that the login does not work", |login| {
                login.shown.matches("Press Enter to try again").count() == time
            });
        }

        fn types(&mut self, keys: &[u8]) {
            self.console.write_all(keys).unwrap();
        }

        fn is_told(&self, signal: Signal) {
            let script = Pid::from_child(&self.script);
            kill_process(script, signal).unwrap();
        }

        fn ends_with(&mut self) -> Option<i32> {
            let mut code = None;
            self.until("the script ends", |login| {
                let ended = login.script.try_wait().unwrap();
                code = ended.and_then(|ended| ended.code());
                ended.is_some()
            });
            code
        }

        fn echoes(&self) -> bool {
            let modes = tcgetattr(&self.theirs).unwrap().local_modes;
            modes.contains(LocalModes::ECHO)
        }
    }

    #[test]
    fn a_login_on_the_drawn_screen_is_all_that_there_is() {
        for shell in SHELLS {
            let mut login = Login::new(shell, "drawn", "exit 0", "exit 0");
            assert_eq!(login.ends_with(), Some(0));
            assert_eq!(login.notes(), [DRAWN]);
            assert!(login.echoes());
            assert_eq!(login.shown, "");
        }
    }

    #[test]
    fn a_bach_that_gave_up_or_failed_three_times_is_followed_by_the_text_login() {
        for shell in SHELLS {
            for (bach, notes) in [
                ("exit 10", vec![DRAWN, TEXT]),
                (
                    "exit 1",
                    vec![DRAWN, "sleep 1", DRAWN, "sleep 1", DRAWN, TEXT],
                ),
                (
                    "kill -SEGV $$",
                    vec![DRAWN, "sleep 1", DRAWN, "sleep 1", DRAWN, TEXT],
                ),
            ] {
                let mut login = Login::new(shell, "text", bach, "exit 0");
                assert_eq!(login.ends_with(), Some(0));
                assert_eq!(login.notes(), notes, "{shell} {bach}");
                assert!(login.shown.contains("so this is the text login."));
            }
        }
    }

    #[test]
    fn told_to_be_the_text_login_it_never_starts_the_drawn_one() {
        for shell in SHELLS {
            let mut login = Login::with(shell, "alone", ("", "exit 1"), &[], &["--text"]);
            for time in 1..3 {
                login.is_asked_to_press_enter(time);
                login.types(b"\n");
            }
            login.is_asked_to_press_enter(3);
            assert_eq!(login.notes(), FIVE_TEXTS.repeat(3), "{shell}");
            assert!(!login.shown.contains("so this is the text login"));
        }
    }

    #[test]
    fn it_writes_down_which_greetd_runs_which_login() {
        let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
        let stat_of = |process: &str| {
            let stat = fs::read_to_string(format!("/proc/{process}/stat")).unwrap();
            let after_the_name = stat.rsplit_once(") ").unwrap().1;
            let words = after_the_name.split_whitespace();
            words.map(String::from).collect::<Vec<_>>()
        };
        let greetd = stat_of("self")[1].clone();
        let says = format!("{} {greetd} {}", boot.trim(), stat_of(&greetd)[19]);
        let nothing = "";
        let old = "echo old >\"$there/greetd\"; echo old >\"$there/greetd.new\"";
        let nobody_reads = "mkfifo \"$there/greetd\" \"$there/greetd.new\"";
        for shell in SHELLS {
            for before in [nothing, old, nobody_reads] {
                for (told, kind) in [(&[][..], "gui"), (&["--text"], "tui")] {
                    let first = with_a_state_folder(before);
                    let tools = [("stty", first.as_str())];
                    let logins = ("exit 10", "exit 0");
                    let mut login = Login::with(shell, "greetd", logins, &tools, told);
                    assert_eq!(login.ends_with(), Some(0));
                    let folder = login.folder.join("state");
                    let kept = fs::read_to_string(folder.join("greetd")).unwrap();
                    assert_eq!(kept, format!("{says} {kind}\n"), "{shell} {before}");
                    assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
                }
            }
        }
    }

    #[test]
    fn what_cannot_be_replaced_by_its_note_holds_up_no_login_and_stays_as_it_is() {
        let in_the_way = [
            "mkdir -p \"$there/greetd.new/in\"",
            "mkdir \"$there/greetd\"; echo preserve >\"$there/greetd/greetd.new\"",
            "mkfifo \"$there/greetd.new\"",
        ];
        for shell in SHELLS {
            for (holds, rm) in in_the_way.into_iter().zip([RM, RM, "exit 1"]) {
                for (told, logins, runs) in [
                    (&[][..], ("exit 0", ""), DRAWN),
                    (&["--text"], ("", "exit 0"), TEXT),
                ] {
                    let first = with_a_state_folder(holds);
                    let tools = [("stty", first.as_str()), ("rm", rm)];
                    let mut login = Login::with(shell, "note", logins, &tools, told);
                    assert_eq!(login.ends_with(), Some(0), "{shell} {holds}");
                    assert_eq!(login.notes(), [runs]);
                    assert_eq!(login.shown, "");
                    let state = login.folder.join("state");
                    let kept = fs::read_to_string(state.join("greetd/greetd.new"));
                    let had_one = holds.contains("preserve");
                    assert_eq!(kept.ok().as_deref(), had_one.then_some("preserve\n"));
                    assert_eq!(fs::read_dir(state).unwrap().count(), 1, "{holds}");
                }
            }
        }
    }

    fn with_a_state_folder(holds: &str) -> String {
        format!(
            "there=\"${{NOTES%/*}}/state\"\n[ -e \"$there\" ] || {{ mkdir \"$there\"\n{holds}\n}}\nexec /usr/bin/stty \"$@\""
        )
    }

    #[test]
    fn a_text_login_that_fails_five_times_waits_for_enter_and_all_begins_again() {
        for shell in SHELLS {
            let mut login = Login::new(shell, "broken", "exit 10", "exit 1");
            let round = [&[DRAWN], &FIVE_TEXTS[..]].concat();
            login.is_asked_to_press_enter(1);
            assert_eq!(login.notes(), round, "{shell}");
            assert!(!login.echoes());
            login.types(b"hunter2\n");
            login.is_asked_to_press_enter(2);
            assert_eq!(login.notes(), [&round[..], &round].concat(), "{shell}");
            assert!(!login.shown.contains("hunter2"));
        }
    }

    #[test]
    fn no_key_ends_or_stops_it_and_a_person_without_enter_starts_nothing() {
        for shell in SHELLS {
            let mut login = Login::new(shell, "keys", "exit 10", "exit 1");
            login.is_asked_to_press_enter(1);
            login.types(&[3, 28, 26]);
            login.types(&[4]);
            login.until("it waits after the end of a line that has none", |login| {
                login.notes().len() > FIVE_TEXTS.len() + 1
            });
            assert_eq!(login.notes()[FIVE_TEXTS.len() + 1..], ["sleep 1"]);
            assert_eq!(login.script.try_wait().unwrap(), None);
            login.types(b"\n");
            login.is_asked_to_press_enter(2);
        }
    }

    #[test]
    fn a_word_to_end_goes_to_the_login_that_runs_and_nothing_starts_after_it() {
        for shell in SHELLS {
            for signal in [Signal::TERM, Signal::HUP] {
                let mut login = Login::new(shell, "ends", ENDS, "exit 0");
                login.until("Bach runs", |login| login.notes().len() == 2);
                login.is_told(signal);
                assert_eq!(login.ends_with(), Some(143));
                assert_eq!(login.notes(), [DRAWN, "here", "told"]);
                assert!(login.echoes());
            }
            let mut login = Login::new(shell, "prompt", "exit 10", "exit 1");
            login.is_asked_to_press_enter(1);
            login.is_told(Signal::TERM);
            assert_eq!(login.ends_with(), Some(143));
        }
    }

    #[test]
    fn a_word_to_end_between_two_logins_counts_too() {
        const TELLS: &str = "[ \"$1\" != icanon ] || [ ! -e \"$NOTES\" ] || kill -TERM $PPID\n\
             exec /usr/bin/stty \"$@\"";
        for shell in SHELLS {
            let tools = [("stty", TELLS)];
            let mut login = Login::with(shell, "between", ("exit 10", "exit 0"), &tools, &[]);
            assert_eq!(login.ends_with(), Some(143));
            assert_eq!(login.notes(), [DRAWN], "{shell}");
        }
    }

    #[test]
    fn a_key_pressed_right_at_the_start_does_not_end_it_and_is_not_shown() {
        const SLOW: &str = "[ \"$1\" != -g ] || { note asks; /bin/sleep 0.3; }\n\
             exec /usr/bin/stty \"$@\"";
        for shell in SHELLS {
            let mut login = Login::with(shell, "start", ("exit 0", ""), &[("stty", SLOW)], &[]);
            login.until("it asks how the console stands", |login| {
                login.notes() == ["asks"]
            });
            login.types(b"hunter2\n");
            login.types(&[3, 28, 26]);
            assert_eq!(login.ends_with(), Some(0));
            assert_eq!(login.notes(), ["asks", DRAWN], "{shell}");
            assert_eq!(login.shown, "", "{shell}");
        }
    }

    #[test]
    fn a_log_that_takes_nothing_holds_up_no_login_and_keeps_one_program_at_most() {
        const STUCK: &str = "trap '' HUP\necho $$ >>\"$NOTES.log\"\nexec /bin/sleep 60";
        for shell in SHELLS {
            let tools = [("logger", STUCK)];
            let mut login = Login::with(shell, "log", ("exit 10", "exit 1"), &tools, &[]);
            for time in 1..4 {
                login.is_asked_to_press_enter(time);
                login.types(b"\n");
            }
            login.is_asked_to_press_enter(4);
            let stuck = fs::read_to_string(login.folder.join("notes.log")).unwrap();
            assert_eq!(stuck.lines().count(), 1, "{shell}");
            let state = Path::new("/proc").join(stuck.trim()).join("stat");
            assert!(state.exists());
            login.is_told(Signal::TERM);
            assert_eq!(login.ends_with(), Some(143));
            login.until("nothing is left of it", |_| {
                fs::read_to_string(&state).map_or(true, |state| state.contains(") Z "))
            });
        }
    }

    #[test]
    fn a_login_that_does_not_end_when_told_is_ended_by_force_at_the_fourth_time() {
        for shell in SHELLS {
            let mut login = Login::new(shell, "deaf", STAYS, "exit 0");
            login.until("Bach runs", |login| login.notes().len() == 2);
            for told in 1..4 {
                login.is_told(Signal::TERM);
                login.until("Bach hears it", |login| login.notes().len() == 2 + told);
            }
            assert_eq!(login.script.try_wait().unwrap(), None);
            login.is_told(Signal::TERM);
            assert_eq!(login.ends_with(), Some(143));
            assert_eq!(login.notes(), [DRAWN, "here", "told", "told", "told"]);
        }
    }

    #[test]
    fn both_logins_get_the_console_and_nothing_else_that_is_open() {
        const LOOKS: &str = "[ -t 0 ] && [ -t 1 ] && [ -t 2 ] && note console\n\
             read -r typed && note \"$typed\"\n\
             [ -e /proc/$$/fd/3 ] && note open\nexit 10";
        for shell in SHELLS {
            let mut login = Login::new(shell, "console", LOOKS, "exit 0");
            login.types(b"kim\n");
            assert_eq!(login.ends_with(), Some(0));
            assert_eq!(login.notes(), [DRAWN, "console", "kim", TEXT]);
        }
    }

    #[test]
    fn the_login_checks_a_password_as_the_lock_does_and_counts_none_that_was_not_given() {
        let service = |name: &str| {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../share/pam.d");
            let text = fs::read_to_string(folder.join(name)).unwrap();
            let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
            let lines = text.lines().map(words);
            lines
                .filter(|line| line.starts_with("auth "))
                .collect::<Vec<_>>()
        };
        let lock = service("bach-lock");
        let mut wanted = vec!["auth requisite pam_nologin.so".to_owned()];
        wanted.push(lock[0].replace("success=ignore", "success=ignore user_unknown=ignore"));
        let ends_when_given_up = "success=1 authtok_err=die conv_err=die";
        wanted.push(lock[1].replace("success=1", ends_when_given_up));
        wanted.push(lock[2].clone());
        wanted.push(lock[3].replace("success=done", "success=ok"));
        for system in ["arch", "debian", "fedora"] {
            assert_eq!(service(&format!("{system}/bach-login")), wanted, "{system}");
        }
    }
}

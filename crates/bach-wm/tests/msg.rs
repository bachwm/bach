#[cfg(test)]
mod msg {
    use std::fs::File;
    use std::io::{BufRead, BufReader, Read};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Output, Stdio};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
    use std::time::{Duration, Instant};

    use bach_wm::talk::{self, Answer, Answering, Door};
    use bach_wm::tell::Question;
    use bach_wm::watch::{self, Board, MAX_WATCHERS};
    use bach_wm_model::state::State;

    const WAIT: Duration = Duration::from_secs(10);

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bach-wm-msg-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run(runtime: &Path, words: &[&str]) -> Output {
        run_into(runtime, words, Stdio::piped())
    }

    fn run_into(runtime: &Path, words: &[&str], out: Stdio) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bach-wm"))
            .arg("msg")
            .args(words)
            .env("XDG_RUNTIME_DIR", runtime)
            .env("WAYLAND_DISPLAY", "wayland-7")
            .stdout(out)
            .output()
            .unwrap()
    }

    fn answered(runtime: &Path, words: &[&str], answer: Answer) -> (Vec<String>, Output) {
        answered_into(runtime, words, answer, Stdio::piped())
    }

    fn answered_into(
        runtime: &Path,
        words: &[&str],
        answer: Answer,
        out: Stdio,
    ) -> (Vec<String>, Output) {
        let path = talk::path(Some(runtime.into()), Some("wayland-7".into())).unwrap();
        let (wakes, woken) = sync_channel(1);
        let door = Door::open(path.clone(), move || {
            let _ = wakes.try_send(());
        });
        let mut door = door.unwrap();
        let other = File::open(runtime).unwrap();
        other.lock().unwrap();
        door.publish(|| true).unwrap();
        assert!(!path.exists());
        other.unlock().unwrap();
        while !path.exists() {
            woken.recv_timeout(WAIT).unwrap();
            door.publish(|| true).unwrap();
        }
        std::thread::scope(|scope| {
            let asking = scope.spawn(|| run_into(runtime, words, out));
            let ask = loop {
                woken.recv_timeout(WAIT).unwrap();
                if let Some(ask) = door.one() {
                    break ask;
                }
            };
            let heard = ask.words.clone();
            ask.answer(answer.map(|text| Answering::Text(Box::new(move || Ok(text)))));
            (heard, asking.join().unwrap())
        })
    }

    struct Running(Child);

    impl Running {
        fn watching_the_mode(runtime: &Path) -> Running {
            let program = Command::new(env!("CARGO_BIN_EXE_bach-wm"))
                .args(["msg", "watch", "mode"])
                .env("XDG_RUNTIME_DIR", runtime)
                .env("WAYLAND_DISPLAY", "wayland-7")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn();
            Running(program.unwrap())
        }

        fn lines(&mut self) -> Receiver<String> {
            let shown = BufReader::new(self.0.stdout.take().unwrap());
            let (tells, told) = sync_channel(100);
            std::thread::spawn(move || {
                let lines = shown.lines().map_while(Result::ok);
                lines.for_each(|line| tells.send(line).unwrap());
            });
            told
        }

        fn ends(&mut self) -> Option<i32> {
            let until = Instant::now() + WAIT;
            loop {
                if let Some(status) = self.0.try_wait().unwrap() {
                    return status.code();
                }
                assert!(Instant::now() < until, "it still runs");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn said(&mut self) -> String {
            let mut said = String::new();
            let mut stderr = self.0.stderr.take().unwrap();
            stderr.read_to_string(&mut said).unwrap();
            said
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[test]
    fn the_words_reach_the_running_bach_wm_and_its_answer_is_printed() {
        let runtime = scratch("done");
        let words = ["run", "foot", "-e", "two words"];
        let (heard, output) = answered(&runtime, &words, Ok("said\n".to_string()));
        assert_eq!(heard, words);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(text(&output.stdout), "said\n");
        let (_, output) = answered(&runtime, &["dance"], Err("cannot dance".to_string()));
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(text(&output.stdout), "");
        let said = text(&output.stderr);
        assert!(said.starts_with("bach-wm: cannot dance\n"), "{said}");
        assert!(said.contains("another build than this one"), "{said}");
    }

    #[test]
    fn an_answer_that_cannot_be_written_is_a_failure() {
        let runtime = scratch("full");
        let words = ["windows", "--json"];
        let into = |out: Stdio| answered_into(&runtime, &words, Ok("[]\n".to_string()), out).1;
        let full = File::options().write(true).open("/dev/full").unwrap();
        let output = into(full.into());
        assert_eq!(output.status.code(), Some(1));
        let why = text(&output.stderr);
        assert!(
            why.starts_with("bach-wm: the answer cannot be written: "),
            "{why}"
        );
        let (gone, out) = std::io::pipe().unwrap();
        drop(gone);
        let output = into(out.into());
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(text(&output.stderr), "");
    }

    fn mode(name: &str) -> State {
        State {
            mode: name.to_string(),
            ..State::default()
        }
    }

    fn watched(runtime: &Path, board: &Board) -> (Running, Door) {
        let path = talk::path(Some(runtime.into()), Some("wayland-7".into())).unwrap();
        let (wakes, woken) = sync_channel(1);
        let door = Door::open(path, move || {
            let _ = wakes.try_send(());
        });
        let mut door = door.unwrap();
        door.publish(|| true).unwrap();
        let program = Running::watching_the_mode(runtime);
        woken.recv_timeout(WAIT).unwrap();
        let ask = door.one().unwrap();
        assert!(watch::asks_to_watch(&ask.words));
        let topics = watch::topics(&ask.words).unwrap();
        let watching = board.watch(topics, mode("default"));
        ask.answer(watching.map(Answering::Watch));
        (program, door)
    }

    #[test]
    fn watch_ends_when_its_reader_has_seen_enough_though_nothing_changes() {
        let runtime = scratch("enough");
        let board = Board::default();
        let others: Vec<_> = (1..MAX_WATCHERS)
            .map(|_| board.watch(vec![Question::Mode], mode("default")).unwrap())
            .collect();
        let (mut program, _door) = watched(&runtime, &board);
        let mut line = String::new();
        let mut shown = BufReader::new(program.0.stdout.take().unwrap());
        shown.read_line(&mut line).unwrap();
        assert_eq!(line, "{\"mode\":\"default\"}\n");
        let another = || board.watch(vec![Question::Mode], mode("default"));
        assert!(another().is_err());
        drop(shown);
        assert_eq!(program.ends(), Some(0));
        assert_eq!(program.said(), "");
        let until = Instant::now() + WAIT;
        while another().is_err() {
            assert!(Instant::now() < until, "its place is still taken");
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(others);
    }

    #[test]
    fn watch_prints_a_line_for_each_change_and_ends_with_bach_wm() {
        let runtime = scratch("watch");
        let board = Board::default();
        let (mut program, door) = watched(&runtime, &board);
        let told = program.lines();
        let line = || told.recv_timeout(WAIT);
        assert_eq!(line().unwrap(), "{\"mode\":\"default\"}");
        board.post(|| mode("resize"));
        assert_eq!(line().unwrap(), "{\"mode\":\"resize\"}");
        drop(board);
        assert_eq!(line(), Err(RecvTimeoutError::Disconnected));
        assert_eq!(program.ends(), Some(1));
        assert_eq!(program.said(), "bach-wm: bach-wm ended\n");
        drop(door);
        let output = run(&runtime, &["watch"]);
        assert!(text(&output.stderr).starts_with("bach-wm: no bach-wm is running here"));
    }

    #[test]
    fn nobody_there_and_no_words_are_said() {
        let runtime = scratch("nobody");
        let output = run(&runtime, &["close"]);
        assert_eq!(output.status.code(), Some(1));
        assert!(text(&output.stderr).starts_with("bach-wm: no bach-wm is running here"));
        let output = run(&runtime, &[]);
        assert_eq!(output.status.code(), Some(2));
        assert!(text(&output.stderr).starts_with("bach-wm: usage:"));
    }
}

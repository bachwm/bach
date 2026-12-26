use super::*;

const WAIT: Duration = Duration::from_secs(20);

fn script(script: &str) -> Vec<String> {
    ["sh", "-c", script, "tmux"].map(str::to_string).to_vec()
}

fn waits(answers: &str, patience: Duration) -> Waits {
    Waits {
        program: Program {
            words: script(answers),
            patience,
        },
        ..Waits::default()
    }
}

fn at(path: &str) -> Server {
    Server::At(path.to_string())
}

fn called(label: &str, folder: &str) -> Server {
    Server::Called {
        label: label.to_string(),
        folder: folder.to_string(),
    }
}

fn usual() -> Server {
    called("default", "/tmp")
}

#[test]
fn the_server_is_the_one_the_client_was_started_for() {
    let of = |words: &[&str]| Server::of(words.join("\0").as_bytes(), b"");
    for words in [
        &["tmux"][..],
        &["/usr/bin/tmux", "new-session", "-L", "x"],
        &["tmux", "-2u", "-f", "-Lx", "attach"],
        &["tmux", "-L"],
        &["tmux", "-L", "default"],
    ] {
        assert_eq!(of(words), usual(), "{words:?}");
    }
    for words in [
        &["tmux", "-L", "work", "attach"][..],
        &["tmux", "-uLwork"],
        &["sh", "/usr/bin/tmux", "-f/a", "-Lwork"],
    ] {
        assert_eq!(of(words), called("work", "/tmp"), "{words:?}");
    }
    let elsewhere = b"HOME=/home/a\0TMUX_TMPDIR=/run/b\0A=1\0";
    assert_eq!(Server::of(b"tmux", elsewhere), called("default", "/run/b"));
    assert_eq!(Server::of(b"tmux", b"TMUX_TMPDIR=\0"), usual());
    for words in [&b"tmux\0-c\0-Lx\0-S\0/run/a"[..], b"tmux\0-S/run/a\0-Lx"] {
        assert_eq!(Server::of(words, elsewhere), at("/run/a"));
        assert_eq!(Server::of(words, b""), at("/run/a"));
    }
}

#[test]
fn each_client_has_the_pane_that_the_server_names_for_it() {
    let mut panes = waits("echo 10 20; echo 12 21", WAIT);
    assert_eq!(panes.pane(10, usual()), Some(20));
    assert_eq!(panes.pane(12, usual()), Some(21));
    assert_eq!(panes.pane(11, usual()), None);
    assert_eq!(panes.told.len(), 1);
}

#[test]
fn each_server_is_asked_in_its_own_words_and_folder() {
    let mut panes = waits(
        r#"case "$1 $2 $3 $TMUX_TMPDIR" in
            "-L work list-clients /tmp") echo 10 20;;
            "-L default list-clients /run/b") echo 10 30;;
            "-S /run/a list-clients "*) echo 10 40;;
        esac"#,
        WAIT,
    );
    assert_eq!(panes.pane(10, called("work", "/tmp")), Some(20));
    assert_eq!(panes.pane(10, called("default", "/run/b")), Some(30));
    assert_eq!(panes.pane(10, at("/run/a")), Some(40));
    assert_eq!(panes.pane(10, usual()), None);
}

#[test]
fn an_answer_that_is_not_whole_is_none() {
    for (answers, patience) in [
        ("echo 10 20; printf '12 2'", WAIT),
        ("echo 10 20; exit 1", WAIT),
        ("echo 10 20; echo 12", WAIT),
        ("echo 10 20; echo; echo 12 21", WAIT),
        ("echo 10 20; kill -9 $$", WAIT),
        ("while :; do echo 10 20; done", WAIT * 3),
        ("echo 10 20; exec >&-; sleep 60", PATIENCE),
        ("echo 10 20; sleep 60", PATIENCE),
    ] {
        let began = Instant::now();
        let pane = waits(answers, patience).pane(10, usual());
        assert_eq!(pane, None, "{answers}");
        assert!(began.elapsed() < WAIT, "{answers}");
    }
    let mut missing = Waits {
        program: Program::of(vec!["/nowhere/tmux".to_string()]),
        ..Waits::default()
    };
    assert_eq!(missing.pane(10, usual()), None);
}

#[test]
fn servers_that_say_nothing_share_one_patience() {
    let mut panes = waits(r#"[ "$2" = work ] || sleep 60; echo 10 20"#, PATIENCE);
    assert_eq!(panes.pane(10, usual()), None);
    assert_eq!(panes.pane(10, called("work", "/tmp")), None);
}

#[test]
fn beside_a_server_that_hangs_the_last_answers_are_told_at_once() {
    let mut panes = Beside::of(script(r#"[ "$2" = work ] || sleep 60; echo 10 20"#));
    let work = called("work", "/tmp");
    assert!(!panes.asks());
    assert!(panes.asker.is_none());
    let until = Instant::now() + WAIT;
    while panes.pane(10, work.clone()) != Some(20) {
        assert!(Instant::now() < until);
        assert!(panes.asks());
        thread::sleep(Duration::from_millis(5));
    }
    let began = Instant::now();
    for _ in 0..100 {
        assert_eq!(panes.pane(10, usual()), None);
        assert_eq!(panes.pane(10, work.clone()), Some(20));
        assert!(panes.asks());
    }
    assert!(began.elapsed() < PATIENCE * 40);
    assert_eq!(panes.pane(10, usual()), None);
    panes.rests();
    assert!(!panes.asks());
}

#[test]
fn a_question_beside_ends_with_the_one_who_asked() {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let asks = thread::spawn(move || {
        let program = Program::of(script("sleep 60"));
        program.clients(&usual(), Duration::from_secs(60), Some(theirs.as_fd()))
    });
    (&ours).write_all(b"??").unwrap();
    let began = Instant::now();
    drop(ours);
    assert_eq!(asks.join().unwrap(), None);
    assert!(began.elapsed() < WAIT);
}

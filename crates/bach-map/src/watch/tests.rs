use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use super::*;
use crate::testing::Place;
use bach_signs::Sign;
use bach_signs::icons::Folder;

const WAIT: Duration = Duration::from_secs(20);

fn watch(script: &'static [&'static str]) -> (Watch, Receiver<()>) {
    watch_with(script, r#"{"*": "terminal"}"#, Places::default())
}

fn watch_with(
    script: &'static [&'static str],
    signs: &str,
    places: Places,
) -> (Watch, Receiver<()>) {
    let (tells, told) = mpsc::channel();
    let eyes = Eyes::new(Signs::read(signs), places);
    let watch = Watch::of(script, Some(eyes), move || {
        let _ = tells.send(());
    });
    (watch.unwrap(), told)
}

#[test]
fn the_colours_and_each_new_state_arrive_and_a_state_that_ends_is_forgotten() {
    const SCRIPT: &[&str] = &[
        "sh",
        "-c",
        r##"case "$*" in
"msg --json settings") echo '{"border":{"focused":"#010203","focused_to":"#040506"}}' ;;
"msg watch windows workspaces monitors") echo nonsense; echo '{"windows":[],"monitors":[]}' ;;
esac"##,
        "sh",
    ];
    let (watch, told) = watch(SCRIPT);
    told.recv_timeout(WAIT).unwrap();
    let seen = watch.news();
    assert_eq!(focus(&seen), [[1, 2, 3, 255], [4, 5, 6, 255]]);
    told.recv_timeout(WAIT).unwrap();
    let until = Instant::now() + WAIT;
    while watch.news().told.is_some() && Instant::now() < until {
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(watch.news().told, None);
}

#[test]
fn a_watch_ends_at_once_while_bach_wm_says_nothing_and_while_it_is_not_there() {
    const SLOW: &[&str] = &["sh", "-c", "exec sleep 600"];
    const WRAPPED: &[&str] = &["sh", "-c", "sleep 600; echo cleanup"];
    const APART: &[&str] = &["sh", "-c", "setsid sleep 30 & sleep 600"];
    const MISSING: &[&str] = &["/nowhere/bach-wm"];
    for program in [SLOW, WRAPPED, APART, MISSING] {
        let (watch, _told) = watch(program);
        thread::sleep(Duration::from_millis(100));
        let begun = Instant::now();
        drop(watch);
        assert!(begun.elapsed() < Duration::from_secs(10), "{program:?}");
    }
}

#[test]
fn what_a_program_between_started_ends_with_the_watch() {
    const SCRIPT: &[&str] = &[
        "sh",
        "-c",
        r##"case "$*" in *settings) exit ;; esac
(echo "{\"windows\":[{\"id\":$(sh -c 'echo $PPID'),\"workspace\":1,\"rect\":{\"x\":0,\"y\":0,\"width\":1,\"height\":1}}],\"monitors\":[]}"; exec sleep 600)
echo cleanup"##,
        "sh",
    ];
    let (watch, told) = watch(SCRIPT);
    told.recv_timeout(WAIT).unwrap();
    let id = watch.news().told.unwrap().windows[0].id;
    let below = std::path::PathBuf::from(format!("/proc/{id}/stat"));
    let runs = || {
        let stat = std::fs::read_to_string(&below).unwrap_or_default();
        let state = stat.rsplit(") ").next().unwrap_or_default().to_string();
        !state.is_empty() && !state.starts_with('Z')
    };
    assert!(runs());
    drop(watch);
    let until = Instant::now() + WAIT;
    while runs() {
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_click_runs_one_command_that_ends_with_the_watch() {
    let folder = std::env::temp_dir().join(format!("bach map click {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let script = r#"folder=$1; shift; case "$*" in *focus-window*) echo "$*" >> "$folder/asked"; sleep 600; echo "$*" >> "$folder/late" ;; *) exec sleep 600 ;; esac"#;
    let kept = folder.to_str().unwrap().to_string();
    let program: Vec<&'static str> = vec!["sh", "-c", script, "sh", kept.leak()];
    let (watch, _told) = watch(program.leak());
    let asked = || std::fs::read_to_string(folder.join("asked")).unwrap_or_default();
    watch.goes_to(Hit::Window(7));
    let until = Instant::now() + WAIT;
    while asked().is_empty() {
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(1));
    }
    watch.goes_to(Hit::Window(8));
    let begun = Instant::now();
    drop(watch);
    assert!(begun.elapsed() < Duration::from_secs(4));
    assert_eq!(asked(), "msg focus-window 7\n");
    assert!(!folder.join("late").exists());
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_command_that_takes_too_long_is_ended_whatever_it_says() {
    for script in ["sleep 600", "while :; do echo word; done"] {
        let (says, heard) = mpsc::channel();
        let slow = Worker::starts(move |over| {
            let until = Instant::now() + Duration::from_millis(50);
            let words = ["-c", script];
            let ended = over.reads((&["sh"], &words), Some(until), |_| None);
            let _ = says.send(ended);
        });
        let slow = slow.unwrap();
        assert_eq!(heard.recv_timeout(WAIT), Ok(Heard::Over), "{script}");
        let until = Instant::now() + WAIT;
        while slow.works() {
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(1));
        }
    }
}

#[test]
fn time_that_is_up_counts_before_what_waits_to_be_read() {
    let (_ours, theirs) = UnixStream::pair().unwrap();
    let (mut writes, reads) = UnixStream::pair().unwrap();
    std::io::Write::write_all(&mut writes, b"word\n").unwrap();
    let over = Over(theirs);
    let out = Some(reads.as_fd());
    assert_eq!(over.waits(out, None), Heard::Ended);
    assert_eq!(over.waits(out, Some(Instant::now())), Heard::Late);
}

#[test]
fn a_line_is_told_once_it_is_whole() {
    let mut held = Vec::new();
    let mut told = Vec::new();
    for piece in ["one\ntw", "o", "\nthree\nfo"] {
        assert!(takes(&mut held, piece.as_bytes(), &mut |line| {
            told.push(line.to_string());
        }));
    }
    assert_eq!(told, ["one\n", "two\n", "three\n"]);
    assert_eq!(held, b"fo");
}

#[test]
fn a_line_may_be_as_long_as_bach_wm_writes_them_however_it_arrives() {
    for (length, fits) in [(LONGEST_LINE, true), (LONGEST_LINE + 1, false)] {
        let mut line = vec![b'x'; length];
        line[length - 1] = b'\n';
        for piece in [PIECE, PIECE - 7, length - 1, length] {
            let mut held = Vec::new();
            let mut told = 0;
            let took = line
                .chunks(piece)
                .all(|piece| takes(&mut held, piece, &mut |_| told += 1));
            assert_eq!((took, told), (fits, usize::from(fits)), "{length} {piece}");
        }
    }
}

#[test]
fn a_program_that_starts_in_a_terminal_is_told_without_a_new_line() {
    const SCRIPT: &str = r##"case "$*" in *settings) exit ;; esac
python3 -c "
import os, pty, time
until = time.monotonic() + 60
while not os.path.exists('$0') and time.monotonic() < until:
    time.sleep(0.005)
pty.spawn(['sleep', '30'])" > /dev/null &
echo "{\"windows\":[{\"id\":1,\"workspace\":1,\"process\":$!,\"spot\":{\"x\":0,\"y\":0,\"width\":1,\"height\":1}}],\"monitors\":[]}"
exec sleep 600"##;
    let go = std::env::temp_dir().join(format!("bach-map-go-{}", std::process::id()));
    let _ = std::fs::remove_file(&go);
    let name: &'static str = go.to_str().unwrap().to_string().leak();
    let (watch, told) = watch(Vec::leak(vec!["sh", "-c", SCRIPT, name]));
    told.recv_timeout(WAIT).unwrap();
    assert!(watch.news().told.unwrap().tenants[0].runs.is_empty());
    std::fs::write(&go, "").unwrap();
    let mut runs = Vec::new();
    while runs != [["sleep"]] && told.recv_timeout(WAIT).is_ok() {
        runs = watch.news().told.unwrap().tenants[0].runs.clone();
    }
    let _ = std::fs::remove_file(&go);
    assert_eq!(runs, [["sleep"]]);
}

#[test]
fn a_tmux_that_hangs_keeps_no_new_state_from_the_bar() {
    const SCRIPT: &str = r##"case "$*" in *settings) exit ;; esac
python3 -c "import pty; pty.spawn(['bash', '-c', 'exec -a tmux sleep 60'])" > /dev/null &
tells() {
echo "{\"windows\":[{\"id\":$1,\"workspace\":1,\"process\":$!,\"rect\":{\"x\":0,\"y\":0,\"width\":1,\"height\":1},\"spot\":{\"x\":0,\"y\":0,\"width\":1,\"height\":1}}],\"monitors\":[]}"
}
while [ ! -e "$0" ]; do tells 0; sleep 0.05; done
for id in $(seq 100); do tells "$id"; done
exec sleep 600"##;
    let place = Place::new();
    let asked = place.path().join("asked").to_str().unwrap().to_string();
    let (tells, told) = mpsc::channel();
    let mut eyes = Eyes::new(Signs::read(r#"{"*": "terminal"}"#), Places::default());
    let hangs = ["sh", "-c", r#": > "$0"; exec sleep 60"#, &asked];
    eyes.panes = Beside::of(hangs.map(str::to_string).to_vec());
    let script = Vec::leak(vec!["sh", "-c", SCRIPT, asked.leak()]);
    let watch = Watch::of(script, Some(eyes), move || {
        let _ = tells.send(());
    });
    let watch = watch.unwrap();
    let told_of = |state: u64| {
        while watch
            .news()
            .told
            .is_none_or(|told| told.windows[0].id < state)
        {
            told.recv_timeout(WAIT).unwrap();
        }
    };
    told_of(1);
    let begun = Instant::now();
    told_of(100);
    assert!(begun.elapsed() < Duration::from_secs(10));
    assert_eq!(watch.news().told.unwrap().tenants[0].runs[0][0], "tmux");
    let begun = Instant::now();
    drop(watch);
    assert!(begun.elapsed() < Duration::from_secs(10));
}

#[test]
fn the_program_in_a_pane_of_tmux_is_told_without_a_new_line() {
    const SCRIPT: &[&str] = &[
        "sh",
        "-c",
        r##"case "$*" in *settings) exit ;; esac
python3 -c "import pty; pty.spawn(['bash', '-c', 'exec -a tmux sleep 60'])" > /dev/null &
echo "{\"windows\":[{\"id\":1,\"workspace\":1,\"process\":$!,\"spot\":{\"x\":0,\"y\":0,\"width\":1,\"height\":1}}],\"monitors\":[]}"
exec sleep 600"##,
        "sh",
    ];
    const TMUX: &str = r##"for one in /proc/[0-9]*; do
read -r words < "$one/comm" && [ "$words" = sleep ] && echo "${one#/proc/} $0"
done 2>/dev/null
exit 0"##;
    let mut pane = Command::new("python3")
        .args(["-c", "import pty; pty.spawn(['sleep', '61'])"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let children = format!("/proc/{0}/task/{0}/children", pane.id());
    let until = Instant::now() + WAIT;
    let mut shell = String::new();
    while shell.is_empty() && Instant::now() < until {
        shell = std::fs::read_to_string(&children)
            .unwrap()
            .trim()
            .to_string();
    }
    let (tells, told) = mpsc::channel();
    let mut eyes = Eyes::new(Signs::read(r#"{"*": "terminal"}"#), Places::default());
    eyes.panes = Beside::of(["sh", "-c", TMUX, &shell].map(str::to_string).to_vec());
    let watch = Watch::of(SCRIPT, Some(eyes), move || {
        let _ = tells.send(());
    });
    let watch = watch.unwrap();
    let mut runs = Vec::new();
    while runs != [["sleep"]] && told.recv_timeout(WAIT).is_ok() {
        runs = watch.news().told.unwrap().tenants[0].runs.clone();
    }
    let _ = pane.kill();
    let _ = pane.wait();
    assert_eq!(runs, [["sleep"]]);
}

#[test]
fn an_icon_that_is_put_into_a_folder_arrives_while_nothing_else_changes() {
    const SCRIPT: &[&str] = &[
        "sh",
        "-c",
        r##"case "$*" in *settings) exit ;; esac
echo '{"windows":[{"id":1,"workspace":1,"app_id":"mine","rect":{"x":0,"y":0,"width":1,"height":1},"spot":{"x":0,"y":0,"width":1,"height":1}}],"monitors":[]}'
echo nonsense
exec sleep 600"##,
        "sh",
    ];
    const SQUARE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><path d="M0 0h2v4H0z"/></svg>"#;
    let place = Place::new();
    let [own, shipped] = ["own", "shipped"].map(|name| place.path().join(name));
    std::fs::create_dir(&shipped).unwrap();
    std::fs::write(shipped.join("vim.svg"), SQUARE).unwrap();
    std::fs::write(shipped.join("names.json"), r#"{"vim": {"apps": ["mine"]}}"#).unwrap();
    let places = Places {
        own: Some(own.clone()),
        shipped: vec![place.path().join("nowhere"), shipped],
    };
    let (watch, told) = watch_with(SCRIPT, "", places);
    let shown = || match watch.news().told.unwrap().tenants[0].sign.clone() {
        Sign::Icon(icon) => icon.name,
        other => format!("{other:?}"),
    };
    told.recv_timeout(WAIT).unwrap();
    assert_eq!(shown(), "vim");
    std::fs::create_dir(&own).unwrap();
    std::fs::write(own.join("mine.svg"), SQUARE).unwrap();
    let until = Instant::now() + WAIT;
    while shown() != "mine" && Instant::now() < until {
        let _ = told.recv_timeout(WAIT);
    }
    assert_eq!(shown(), "mine");
}

#[test]
fn the_folder_is_looked_at_in_time_whatever_the_windows_do() {
    let place = Place::new();
    let places = Places {
        own: Some(place.path().to_path_buf()),
        shipped: Vec::new(),
    };
    let mut eyes = Eyes::new(Signs::default(), places);
    eyes.begins();
    eyes.looks();
    let next = eyes.next.unwrap();
    std::fs::write(place.path().join("mine.svg"), "").unwrap();
    eyes.looks();
    assert_eq!(eyes.next, Some(next));
    assert_eq!(*eyes.icons.folders().own, Folder::default());
    eyes.next = Some(Instant::now());
    eyes.looks();
    assert_ne!(*eyes.icons.folders().own, Folder::default());
    assert!(eyes.next.unwrap() > next);
}

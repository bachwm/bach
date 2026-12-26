use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::*;
use crate::tmux::Waits;

struct Shown {
    pane: Option<u32>,
    asked: Vec<(u32, Server)>,
}

impl Panes for Shown {
    fn pane(&mut self, client: u32, server: Server) -> Option<u32> {
        self.asked.push((client, server));
        self.pane
    }
}

fn called(comm: &str, words: &[&str]) -> Names {
    names(format!("{comm}\n").as_bytes(), words.join("\0").as_bytes())
}

#[test]
fn a_program_is_known_by_its_script_its_file_and_its_own_name() {
    assert_eq!(called("nvim", &["/usr/bin/nvim", "notes"]), ["nvim"]);
    assert_eq!(called("zsh", &["-zsh"]), ["zsh"]);
    assert_eq!(
        called("python3.12", &["python3", "server.py"]),
        ["server", "python3.12", "python3"]
    );
    assert_eq!(
        called("python3", &["python3", "-m", "http.server"]),
        ["http.server", "python3"]
    );
    assert_eq!(
        called("node", &["node", "/lib/@openai/codex/bin/codex.js"]),
        ["codex", "node"]
    );
    assert_eq!(
        called("claude", &["node", "/lib/claude-code/cli.js"]),
        ["cli", "claude", "node"]
    );
    assert_eq!(
        called("sudo", &["sudo", "-E", "A=1", "vim", "/etc/fstab"]),
        ["vim", "sudo"]
    );
    for words in [
        &["sudo", "-u", "postgres", "psql"][..],
        &["sudo", "-nu", "postgres", "psql", "-d", "shop"],
        &["sudo", "-upostgres", "psql"],
        &["sudo", "--user", "postgres", "--", "psql"],
        &["sudo", "--user=postgres", "nice", "-n", "5", "psql"],
    ] {
        assert_eq!(called("sudo", words), ["psql", "sudo"], "{words:?}");
    }
    assert_eq!(called("sudo", &["sudo", "-i"]), ["sudo"]);
    assert_eq!(called("bash", &["bash", "./go.sh"]), ["go", "bash"]);
    assert_eq!(called("2.1.3", &["claude"]), ["claude", "2.1.3"]);
    assert_eq!(called("kworker", &[]), ["kworker"]);
    assert_eq!(called("", &[]), Names::new());
}

#[test]
fn each_terminal_is_told_once_by_the_program_in_front() {
    let read = |path: &str| {
        let text = match path {
            "10/stat" => "10 (zsh) S 9 10 10 34816 20 0",
            "11/stat" => "11 (cat) S 9 10 10 34816 20 0",
            "12/stat" => "12 (kitten) S 9 12 12 0 -1 0",
            "13/stat" => "13 (a (b) c) S 9 13 13 34817 13 0",
            "20/comm" => "vim\n",
            "20/cmdline" => "vim\0notes",
            "13/comm" => "zsh\n",
            _ => return None,
        };
        Some(text.as_bytes().to_vec())
    };
    let runs = of_children(
        9,
        [10, 11, 12, 13, 14].into_iter(),
        &read,
        &mut Waits::default(),
    );
    assert_eq!(runs, [["vim"], ["zsh"]]);
    assert_eq!(numbers(b"10 11 x 12\n"), [10, 11, 12]);
}

#[test]
fn the_console_that_the_terminal_itself_was_started_from_is_no_window_of_it() {
    let read = |path: &str| {
        let text = match path {
            "9/stat" => "9 (kitty) S 8 9 5 1027 6 0",
            "11/stat" => "11 (kitten) S 9 9 5 1027 6 0",
            "12/stat" => "12 (zsh) S 9 12 12 34816 20 0",
            "13/stat" => "13 (kitten) S 9 9 5 1027 6 0",
            "6/comm" => "bach\n",
            "6/cmdline" => "bach\0--tty",
            "20/comm" => "nvim\n",
            "20/cmdline" => "nvim",
            _ => return None,
        };
        Some(text.as_bytes().to_vec())
    };
    let children = [11, 12, 13].into_iter();
    let runs = of_children(9, children, &read, &mut Waits::default());
    assert_eq!(runs, [["nvim"]]);
}

#[test]
fn a_terminal_with_tmux_shows_what_runs_in_the_pane_in_view() {
    let read = |path: &str| {
        let text = match path {
            "10/stat" => "10 (zsh) S 9 10 10 34816 11 0",
            "11/comm" => "tmux: client\n",
            "11/cmdline" => "tmux\0-L\0work",
            "11/environ" => "TMUX_TMPDIR=/run/a",
            "30/stat" => "30 (zsh) S 29 30 30 34817 31 0",
            "31/comm" => "vim\n",
            "31/cmdline" => "vim\0notes",
            _ => return None,
        };
        Some(text.as_bytes().to_vec())
    };
    let sees = |pane: Option<u32>| {
        let mut shown = Shown {
            pane,
            asked: Vec::new(),
        };
        let runs = of_children(9, [10].into_iter(), &read, &mut shown);
        let server = Server::Called {
            label: "work".to_string(),
            folder: "/run/a".to_string(),
        };
        assert_eq!(shown.asked, [(11, server)]);
        runs
    };
    assert_eq!(sees(Some(30)), [["vim"]]);
    assert_eq!(sees(None), [["tmux", "tmux: client"]]);
    assert_eq!(sees(Some(40)), [["tmux", "tmux: client"]]);
}

type Process = (u32, u32, &'static [&'static str], &'static [u32]);

fn in_a_terminal(front: u32, processes: &[Process]) -> Vec<Names> {
    let read = |path: &str| {
        let (process, path) = path.split_once('/')?;
        let process: u32 = process.parse().ok()?;
        let mut all = processes.iter();
        let (_, group, words, children) = all.find(|one| one.0 == process)?;
        let called = name(words.first()?);
        let text = match path {
            "stat" => format!("{process} ({called}) S 9 {group} 10 34816 {front} 0"),
            "comm" => format!("{called}\n"),
            "cmdline" => words.join("\0"),
            _ => {
                assert_eq!(path, format!("task/{process}/children"));
                children.iter().map(|child| format!("{child} ")).collect()
            }
        };
        Some(text.into_bytes())
    };
    of_children(9, [10].into_iter(), &read, &mut Waits::default())
}

#[test]
fn a_script_leads_to_the_program_it_waits_for() {
    let shell: Process = (10, 10, &["-zsh"], &[20]);
    let of = |processes: &[Process]| {
        let all: Vec<Process> = [&[shell][..], processes].concat();
        in_a_terminal(20, &all)
    };
    let vim: Process = (22, 20, &["vim", "notes"], &[]);
    let early: Process = (21, 20, &["cat"], &[]);
    let script: Process = (20, 20, &["bash", "/bin/edit.sh"], &[21, 22]);
    assert_eq!(of(&[script, early, vim]), [["edit", "vim", "bash"]]);
    let bare: Process = (20, 20, &["bash", "/bin/edit.sh"], &[]);
    assert_eq!(of(&[bare]), [["edit", "bash"]]);
    let apart: Process = (22, 22, &["vim", "notes"], &[]);
    assert_eq!(of(&[script, apart]), [["edit", "bash"]]);
    let commands: Process = (20, 20, &["sh", "-c", "vim notes; true"], &[22]);
    assert_eq!(of(&[commands, vim]), [["vim", "sh"]]);
    let options: Process = (20, 20, &["zsh", "-o", "vi", "-ec", "vim; true"], &[22]);
    assert_eq!(of(&[options, vim]), [["vim", "zsh"]]);
    let login: Process = (20, 20, &["-bash", "-c", "vim notes; true"], &[22]);
    assert_eq!(of(&[login, vim]), [["vim", "bash"]]);
    let subshell: Process = (20, 20, &["-zsh"], &[22]);
    assert_eq!(of(&[subshell, vim]), [["vim", "zsh"]]);
    let twice: Process = (22, 20, &["sh", "/bin/open"], &[23]);
    let nvim: Process = (23, 20, &["nvim"], &[]);
    let through = ["edit", "open", "nvim", "bash", "sh"];
    assert_eq!(of(&[script, twice, nvim]), [through]);
}

#[test]
fn the_first_word_after_the_options_of_a_shell_is_its_script() {
    for (words, script) in [
        (&["bash", "./build=debug.sh", "vim"][..], "build=debug"),
        (&["bash", "-e", "42", "vim"], "42"),
        (&["bash", "--", "-odd.sh", "vim"], "odd"),
        (&["bash", "-", "edit.sh", "vim"], "edit"),
        (&["bash", "+o", "vi", "go.sh", "vim"], "go"),
    ] {
        assert_eq!(called("bash", words), [script, "bash"], "{words:?}");
    }
    let shell: Process = (10, 10, &["-zsh"], &[20]);
    let script: Process = (20, 20, &["bash", "./build=debug.sh", "vim"], &[22]);
    let nvim: Process = (22, 20, &["nvim"], &[]);
    let seen = in_a_terminal(20, &[shell, script, nvim]);
    assert_eq!(seen, [["build=debug", "nvim", "bash"]]);
}

#[test]
fn only_a_shell_leads_to_what_it_started() {
    let shell: Process = (10, 10, &["-zsh"], &[20]);
    let python: Process = (22, 20, &["python3"], &[]);
    let of = |words: &'static [&'static str]| {
        let front: Process = (20, 20, words, &[22]);
        in_a_terminal(20, &[shell, front, python])
    };
    assert_eq!(of(&["make", "bash"]), [["make"]]);
    assert_eq!(of(&["sudo", "make", "sh"]), [["make", "sudo"]]);
    assert_eq!(
        of(&["env", "A=1", "bash", "go.sh"]),
        [["go", "env", "python3", "bash"]]
    );
}

#[test]
fn a_shell_at_its_prompt_is_only_the_shell() {
    let helper: Process = (11, 10, &["vim"], &[]);
    let prompt: Process = (10, 10, &["-zsh"], &[11]);
    assert_eq!(in_a_terminal(10, &[prompt, helper]), [["zsh"]]);
    let started: Process = (10, 10, &["zsh", "-c", "vim; exec zsh"], &[11]);
    assert_eq!(in_a_terminal(10, &[started, helper]), [["vim", "zsh"]]);
}

#[test]
fn a_terminal_that_was_started_with_a_script_shows_its_program() {
    let nvim: Process = (22, 10, &["nvim"], &[]);
    let script: Process = (10, 10, &["bash", "-", "./edit.sh"], &[22]);
    let seen = in_a_terminal(10, &[script, nvim]);
    assert_eq!(seen, [["edit", "nvim", "bash"]]);
}

#[test]
fn a_chain_of_scripts_is_followed_only_so_far() {
    let ring: Process = (10, 10, &["sh", "/bin/ring"], &[10]);
    assert_eq!(in_a_terminal(10, &[ring]), [["ring", "sh"]]);
}

#[test]
fn a_shell_is_not_named_by_its_commands() {
    assert_eq!(called("sh", &["sh", "-c", "exec something"]), ["sh"]);
    assert_eq!(
        called("bash", &["-bash", "-c", "vim notes; true"]),
        ["bash"]
    );
    assert_eq!(called("bash", &["bash", "--rcfile", "/tmp/rc"]), ["bash"]);
    assert_eq!(called("bash", &["bash", "-s", "vim"]), ["bash"]);
    assert_eq!(
        called("zsh", &["zsh", "-o", "vi", "/bin/go.sh"]),
        ["go", "zsh"]
    );
}

#[test]
fn the_kernel_tells_what_runs_in_a_terminal_of_this_process() {
    let mut child = Command::new("python3")
        .args(["-c", "import pty; pty.spawn(['sleep', '30'])"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    let mut seen = runs(child.id(), &mut Waits::default());
    while seen != [["sleep"]] && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
        seen = runs(child.id(), &mut Waits::default());
    }
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(seen, [["sleep"]]);
}

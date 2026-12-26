use std::fs::{self, File};
use std::io::Read;

use crate::known::{OF_A_SHELL, RUNNERS, SHELLS, WRAPPERS, Wrapper};
use crate::sign::bare;
use crate::tmux::{Panes, Server, TMUX};

const MOST_THREADS: usize = 64;
const MOST_CHILDREN: usize = 128;
const MOST_DEEP: usize = 8;
const MOST_READ: u64 = 4096;
const MOST_VARIABLES: u64 = 256 << 10;
const VARIABLES: &str = "/environ";

pub type Names = Vec<String>;

pub fn runs(process: u32, panes: &mut impl Panes) -> Vec<Names> {
    let children = threads(process).into_iter().flat_map(|thread| {
        let children = of_the_kernel(&format!("{process}/task/{thread}/children"));
        numbers(&children.unwrap_or_default())
    });
    of_children(process, children.take(MOST_CHILDREN), &of_the_kernel, panes)
}

fn of_the_kernel(path: &str) -> Option<Vec<u8>> {
    let mut read = Vec::new();
    let file = File::open(format!("/proc/{path}")).ok()?;
    let most = match path.ends_with(VARIABLES) {
        true => MOST_VARIABLES,
        false => MOST_READ,
    };
    file.take(most).read_to_end(&mut read).ok()?;
    Some(read)
}

fn threads(process: u32) -> Vec<u32> {
    let threads = fs::read_dir(format!("/proc/{process}/task"));
    let threads = threads.into_iter().flatten().flatten();
    let number = |entry: fs::DirEntry| entry.file_name().to_str()?.parse().ok();
    threads.filter_map(number).take(MOST_THREADS).collect()
}

fn numbers(written: &[u8]) -> Vec<u32> {
    let written = String::from_utf8_lossy(written);
    let numbers = written.split_ascii_whitespace();
    numbers.filter_map(|number| number.parse().ok()).collect()
}

fn of_children(
    process: u32,
    children: impl Iterator<Item = u32>,
    read: &impl Fn(&str) -> Option<Vec<u8>>,
    panes: &mut impl Panes,
) -> Vec<Names> {
    let own = Stat::of(process, read).map(|stat| stat.terminal);
    let mut seen = Vec::from_iter(own);
    let mut runs = Vec::new();
    for child in children {
        let Some(Stat {
            terminal, front, ..
        }) = Stat::of(child, read)
        else {
            continue;
        };
        if seen.contains(&terminal) {
            continue;
        }
        seen.push(terminal);
        let front = Front::of(front, read);
        let within = front.is_tmux.then(|| {
            let variables = read(&format!("{}{VARIABLES}", front.process));
            let server = Server::of(&front.words, &variables.unwrap_or_default());
            let pane = panes.pane(front.process, server)?;
            Some(Front::of(Stat::of(pane, read)?.front, read).names)
        });
        runs.push(within.flatten().unwrap_or(front.names));
    }
    runs
}

struct Front {
    process: u32,
    words: Vec<u8>,
    names: Names,
    is_tmux: bool,
}

impl Front {
    fn of(group: u32, read: &impl Fn(&str) -> Option<Vec<u8>>) -> Front {
        let mut process = group;
        let mut scripts = Names::new();
        let mut shells = Names::new();
        for _ in 0..MOST_DEEP {
            let Some(next) = started_in(process, group, read) else {
                break;
            };
            let (names, _) = known(process, read);
            let (shell, script) = names.into_iter().partition(|name| is_a_shell(name));
            scripts.extend::<Names>(script);
            shells.extend::<Names>(shell);
            process = next;
        }
        let (names, words) = known(process, read);
        let is_tmux = names.iter().any(|name| name == TMUX);
        let mut all: Names = Vec::new();
        for name in scripts.into_iter().chain(names).chain(shells) {
            if !all.contains(&name) {
                all.push(name);
            }
        }
        Front {
            process,
            words,
            names: all,
            is_tmux,
        }
    }
}

fn known(process: u32, read: &impl Fn(&str) -> Option<Vec<u8>>) -> (Names, Vec<u8>) {
    let called = read(&format!("{process}/comm")).unwrap_or_default();
    let words = read(&format!("{process}/cmdline")).unwrap_or_default();
    (names(&called, &words), words)
}

fn started_in(process: u32, group: u32, read: &impl Fn(&str) -> Option<Vec<u8>>) -> Option<u32> {
    let words = plain_text(&read(&format!("{process}/cmdline"))?);
    let mut words = words.iter().map(String::as_str);
    program(&mut words).filter(|program| is_a_shell(program))?;
    if given(&mut words) == Given::Nothing && Stat::of(process, read)?.session == process {
        return None;
    }
    let children = read(&format!("{process}/task/{process}/children"))?;
    let mut children = numbers(&children).into_iter().take(MOST_CHILDREN).rev();
    children.find(|child| Stat::of(*child, read).is_some_and(|child| child.group == group))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stat {
    group: u32,
    session: u32,
    terminal: i64,
    front: u32,
}

impl Stat {
    fn of(process: u32, read: &impl Fn(&str) -> Option<Vec<u8>>) -> Option<Stat> {
        let stat = read(&format!("{process}/stat"))?;
        let name_ends = stat.iter().rposition(|byte| *byte == b')')?;
        let after = std::str::from_utf8(stat.get(name_ends + 1..)?).ok()?;
        let mut after = after.split_ascii_whitespace().skip(2);
        Some(Stat {
            group: after.next()?.parse().ok()?,
            session: after.next()?.parse().ok()?,
            terminal: after.next()?.parse().ok().filter(|number| *number != 0)?,
            front: after.next()?.parse().ok().filter(|number| *number > 0)?,
        })
    }
}

fn plain_text(words: &[u8]) -> Vec<String> {
    words
        .split(|byte| *byte == 0)
        .map(|word| String::from_utf8_lossy(word).into_owned())
        .filter(|word| !word.is_empty())
        .collect()
}

pub fn names(called: &[u8], words: &[u8]) -> Names {
    let words = plain_text(words);
    let called = name(String::from_utf8_lossy(called).trim());
    let mut words = words.iter().map(String::as_str);
    let mut names = Vec::new();
    match program(&mut words) {
        Some(first) if is_a_shell(&first) => {
            if let Given::Script(script) = given(&mut words) {
                names.push(name(script));
            }
            names.extend([called, first]);
        }
        Some(first) if RUNNERS.contains(&bare(&first)) => {
            names.extend(words.find(|word| is_plain(word)).map(name));
            names.extend([called, first]);
        }
        Some(first) => names.extend([first, called]),
        None => names.push(called),
    }
    names.retain(|name| !name.is_empty());
    names.dedup();
    names
}

fn program<'a>(words: &mut impl Iterator<Item = &'a str>) -> Option<String> {
    let mut at = words.next().map(name);
    while let Some(wrapper) = at.as_deref().and_then(wrapper) {
        at = started_by(wrapper, words).map(name);
    }
    at
}

fn is_plain(word: &str) -> bool {
    word.parse::<f64>().is_err() && !word.starts_with('-') && !word.contains('=')
}

fn is_a_shell(program: &str) -> bool {
    SHELLS.contains(&bare(program))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Given<'a> {
    Nothing,
    Commands,
    Script(&'a str),
}

fn given<'a>(words: &mut impl Iterator<Item = &'a str>) -> Given<'a> {
    while let Some(word) = words.next() {
        if matches!(word, "-" | "--") {
            return words.next().map_or(Given::Nothing, Given::Script);
        }
        let turned_off = word.strip_prefix('+').map(|letters| format!("-{letters}"));
        let option = turned_off.as_deref().unwrap_or(word);
        let Some(letters) = option.strip_prefix('-') else {
            return Given::Script(word);
        };
        let is_short = !letters.starts_with('-');
        if is_short && letters.contains('c') {
            return Given::Commands;
        }
        if is_short && letters.contains('s') {
            return Given::Nothing;
        }
        if OF_A_SHELL.wants_a_value(option) {
            words.next();
        }
    }
    Given::Nothing
}

fn wrapper(program: &str) -> Option<&'static Wrapper> {
    WRAPPERS.iter().find(|wrapper| wrapper.program == program)
}

fn started_by<'a>(wrapper: &Wrapper, words: &mut impl Iterator<Item = &'a str>) -> Option<&'a str> {
    while let Some(word) = words.next() {
        if is_plain(word) {
            return Some(word);
        }
        if wrapper.wants_a_value(word) {
            words.next();
        }
    }
    None
}

impl Wrapper {
    fn wants_a_value(&self, option: &str) -> bool {
        if let Some(word) = option.strip_prefix("--") {
            return self.words.contains(&word);
        }
        let letters = option.strip_prefix('-').unwrap_or_default();
        let wants = letters.find(|letter| self.letters.contains(letter));
        wants.is_some_and(|at| at + 1 == letters.len())
    }
}

pub fn name(path: &str) -> String {
    let last = path.trim_end_matches('/').rsplit('/').next();
    let last = last.unwrap_or_default().trim_start_matches('-');
    let last = last.to_lowercase();
    let endings = [".js", ".mjs", ".cjs", ".ts", ".py", ".sh", ".rb", ".pl"];
    let ending = endings.iter().find_map(|ending| last.strip_suffix(ending));
    ending.unwrap_or(&last).to_string()
}

#[cfg(test)]
mod tests;

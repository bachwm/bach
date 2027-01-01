use std::path::{Path, PathBuf};

use bach_status::{Status, WmStatus, X11Status};

use super::bach::{Entry, entry, logs};
use super::machine::Machine;
use super::performance;
use super::{clean, examined, shown};

const INTRO: &str = "Bach report

For a bug report, made by `bachctl doctor report`.
Names of people, computers, programs, monitors and files are left out.
[user], [computer], [path] or a word in braces stands where one was.";
const NOT_KNOWN: &str = "not known";
const LEFT_OUT: &str = "left out";
const CARDS: &str = "/sys/class/drm";
const OF_THE_SYSTEM: [&str; 5] = ["dev", "etc", "proc", "sys", "usr"];
const LINES: usize = 200;
const TOO_MUCH: [&str; 4] = ["command", "look", "model", "quiet"];
const TOO_OFTEN: [&str; 2] = ["Scanned", "window manager rounds"];

pub struct Written {
    pub text: String,
    pub file: Result<PathBuf, String>,
}

impl Written {
    pub fn on(machine: &Machine, waits: impl FnOnce()) -> Written {
        let performance = performance::measured(machine, waits);
        let text = text(machine, performance);
        let mut file = Err(String::new());
        for folder in folders(machine) {
            file = machine.keeps(&folder, &text);
            if file.is_ok() {
                break;
            }
        }
        Written { text, file }
    }
}

fn folders(machine: &Machine) -> impl Iterator<Item = PathBuf> {
    let told = machine.asks("xdg-user-dir", &["DOCUMENTS"]);
    let told = told.map(|told| PathBuf::from(told.trim_end_matches('\n')));
    let home = machine.home();
    let folders = [told.unwrap_or_default(), home.join("Documents"), home];
    folders.into_iter().filter(|folder| folder.is_absolute())
}

fn text(machine: &Machine, performance: String) -> String {
    let status = match &machine.status() {
        Some(status) => without_names(status).text(),
        None => "Bach does not run or did not answer\n".to_string(),
    };
    let checked = examined(machine).without_names();
    let mut text = INTRO.to_string();
    let parts = [
        ("Computer", computer(machine)),
        ("Status", status),
        ("Performance", performance),
        ("What `bachctl doctor` found", checked),
        ("Log before the newest one", log(machine, "blackbox.old")),
        ("Newest log", log(machine, "blackbox")),
    ];
    for (name, part) in parts {
        let part = if part.is_empty() { "nothing\n" } else { &part };
        text.push_str(&format!("\n\n== {name}\n{}", part.trim_end()));
    }
    masked(machine, &text)
}

fn value<'a>(text: &'a str, name: &str, sign: char) -> Option<&'a str> {
    let mut lines = text.lines().filter_map(|line| line.split_once(sign));
    let (_, value) = lines.find(|(key, _)| key.trim() == name)?;
    Some(value.trim().trim_matches('"'))
}

fn computer(machine: &Machine) -> String {
    let read = |path: &str| machine.text(Path::new(path)).unwrap_or_default();
    let (system, processor, memory) = (
        machine.os_release(),
        read("/proc/cpuinfo"),
        read("/proc/meminfo"),
    );
    let packaged = match machine.is_packaged() {
        true => "installed as a package",
        false => "not installed as a package",
    };
    let known = |found: Option<&str>| clean(found.unwrap_or(NOT_KNOWN));
    let mut text = format!(
        "bachctl: {}, {packaged}\nsystem: {}\nkernel: {}\nprocessor: {}\nmemory: {}\n",
        bach_version::line(),
        known(value(&system, "PRETTY_NAME", '=')),
        clean(read("/proc/sys/kernel/osrelease").trim()),
        known(value(&processor, "model name", ':')),
        known(value(&memory, "MemTotal", ':')),
    );
    let mut cards = machine.names_in(Path::new(CARDS));
    cards.retain(|name| name.starts_with("card") && !name.contains('-'));
    cards.sort_unstable();
    for card in cards {
        let about = read(&format!("{CARDS}/{card}/device/uevent"));
        let told = |name| known(value(&about, name, '='));
        let (driver, id) = (told("DRIVER"), told("PCI_ID"));
        text.push_str(&format!("graphics card: {driver}, {id}\n"));
    }
    text
}

fn without_names(status: &Status) -> Status {
    let left_out = || LEFT_OUT.to_string();
    let status = status.clone();
    Status {
        version: status.version,
        card: status.card,
        card_passed_over: status.card_passed_over,
        other_cards: status.other_cards,
        drawing: status.drawing,
        left_out: status.left_out,
        session: status.session,
        power: status.power,
        lid: status.lid,
        settings: status.settings,
        monitors: status.monitors,
        screens: status.screens,
        captured_windows: status.captured_windows,
        wayland: status.wayland,
        black_box: status.black_box.map(|(_, lost)| (left_out(), lost)),
        display_errors: status.display_errors,
        main_loop: status.main_loop,
        smoothness: status.smoothness,
        started_over: status.started_over,
        main: status.main,
        lock_line: Some(left_out()),
        lock: status.lock,
        wm: status.wm.map(|wm| WmStatus {
            program: None,
            next: None,
            ..wm
        }),
        x11: status.x11.map(|x11| X11Status {
            program: "its program".to_string(),
            ..x11
        }),
        ..Status::default()
    }
}

fn log(machine: &Machine, name: &str) -> String {
    let text = machine.text(&logs(machine).join(name)).unwrap_or_default();
    let counts = |entry: &Entry<'_>| {
        !TOO_MUCH.contains(&entry.kind)
            && !TOO_OFTEN
                .iter()
                .any(|begins| entry.text.starts_with(begins))
    };
    let entries: Vec<Entry<'_>> = text.lines().filter_map(entry).filter(counts).collect();
    let first = entries.len().saturating_sub(LINES);
    let last = entries.iter().skip(first);
    last.map(|entry| {
        let (seconds, rest) = (entry.ms / 1_000, entry.ms % 1_000);
        format!("{seconds}.{rest:03} {} {}\n", entry.kind, entry.text)
    })
    .collect()
}

fn masked(machine: &Machine, text: &str) -> String {
    let computer = machine.text(Path::new("/proc/sys/kernel/hostname"));
    let computer = computer.unwrap_or_default();
    let user = machine.account().ok().flatten();
    let user = user.or_else(|| machine.word("USER").map(str::to_string));
    let user = user.unwrap_or_default();
    let masked = |line: &str| {
        let line = without_a_path(line);
        let line = without_word(&line, computer.trim(), "[computer]");
        let line = without_word(&line, &user, "[user]");
        format!("{}\n", shown(&line))
    };
    text.lines().map(masked).collect()
}

fn without_word(text: &str, word: &str, instead: &str) -> String {
    if word.is_empty() {
        return text.to_string();
    }
    let mut told = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(word) {
        told.push_str(before);
        let is_part =
            told.ends_with(char::is_alphanumeric) || after.starts_with(char::is_alphanumeric);
        told.push_str(if is_part { word } else { instead });
        rest = after;
    }
    told.push_str(rest);
    told
}

fn without_a_path(line: &str) -> String {
    let mut slashes = line.match_indices('/').map(|(at, _)| line.split_at(at));
    let hidden = slashes.find(|(before, path)| {
        let goes_on = |c: char| c.is_alphanumeric() || "/)}~._-".contains(c);
        let top = path.split('/').nth(1).unwrap_or_default();
        !before.ends_with(goes_on) && !OF_THE_SYSTEM.contains(&top)
    });
    hidden.map_or_else(|| line.to_string(), |(before, _)| format!("{before}[path]"))
}

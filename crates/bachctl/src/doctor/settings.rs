use std::path::{Path, PathBuf};

use bach_config::theme::{self, Choice, Theme, USUAL};
use bach_config::wm::{Action, KeyLine, WmSettings};
use bach_config::{Command, Error, Locking, Manager, Settings};

use super::Finding;
use super::machine::{Machine, last_part};

pub const BACH_WM: &str = "bach-wm";
const TERMINALS: [&str; 3] = ["kitty", "foot", "alacritty"];
const SHELLS: [&str; 4] = ["sh", "bash", "zsh", "dash"];
const OF_THE_SHELL: [&str; 28] = [
    "alias", "break", "case", "cd", "command", "continue", "echo", "eval", "exit", "export",
    "false", "for", "function", "if", "local", "printf", "pwd", "read", "return", "set", "source",
    "test", "trap", "true", "umask", "unset", "until", "while",
];
const MISTAKES_SHOWN: usize = 5;
const BARS: [&str; 12] = [
    "ags",
    "eww",
    "hyprpanel",
    "ironbar",
    "nwg-panel",
    "qs",
    "quickshell",
    "sfwbar",
    "waybar",
    "xfce4-panel",
    "yambar",
    "zebar",
];
const DESKTOP: &str = "/usr/share/bach/desktop";
const SHARED: &str = "/usr/share/bach";

pub struct Read<T> {
    path: PathBuf,
    found: Result<Option<T>, Vec<String>>,
}

impl<T> Read<T> {
    fn of(machine: &Machine, name: &str, read: impl Fn(&[u8]) -> Result<T, Vec<Error>>) -> Read<T> {
        Read::at(machine, machine.config_home().join("bach").join(name), read)
    }

    fn or_the_default(
        machine: &Machine,
        name: &str,
        read: impl Fn(&[u8]) -> Result<T, Vec<Error>>,
    ) -> Read<T> {
        let mut found = (machine.config_folders().into_iter())
            .map(|folder| Read::at(machine, folder.join("bach").join(name), &read));
        found
            .find(|read| !matches!(read.found, Ok(None)))
            .unwrap_or_else(|| Read::of(machine, name, &read))
    }

    fn at(
        machine: &Machine,
        path: PathBuf,
        read: impl Fn(&[u8]) -> Result<T, Vec<Error>>,
    ) -> Read<T> {
        let found = match machine.read(&path) {
            Ok(Some(bytes)) => read(&bytes).map(Some).map_err(|errors| {
                errors
                    .iter()
                    .map(|error| format!("{}:{error}", path.display()))
                    .collect()
            }),
            Ok(None) => Ok(None),
            Err(why) => Err(vec![why]),
        };
        Read { path, found }
    }

    pub fn values(&self) -> Option<&T> {
        self.found.as_ref().ok()?.as_ref()
    }

    pub fn finding(&self, checks: &str) -> Option<Finding> {
        let name = self.path.display();
        match &self.found {
            Ok(None) => None,
            Ok(Some(_)) => Some(
                Finding::fine(told!("{name} has no mistakes"))
                    .in_short(last_part(&name.to_string())),
            ),
            Err(mistakes) => Some(broken(&self.path, mistakes, checks)),
        }
    }
}

fn broken(path: &Path, mistakes: &[String], checks: &str) -> Finding {
    let mut more: Vec<String> = mistakes.iter().take(MISTAKES_SHOWN).cloned().collect();
    let left = mistakes.len().saturating_sub(more.len());
    if left > 0 {
        more.push(format!("and {left} more"));
    }
    Finding::problem(told!("{file} cannot be used", file = path.display()))
        .with(more)
        .fixed_by(format!("correct the file; `{checks}` checks it again"))
}

pub struct Files {
    pub bach: Read<Settings>,
    pub wm: Read<WmSettings>,
    pub power: Read<bach_config::power::Power>,
    pub theme: Read<Choice>,
    worn: Read<Theme>,
    autoname: Read<bach_config::autoname::Autoname>,
}

fn worn(machine: &Machine, choice: &Read<Choice>) -> Read<Theme> {
    let name = choice.values().map_or(USUAL, |choice| &choice.theme);
    let file = format!("themes/{name}.kdl");
    let own = Read::of(machine, &file, theme::read);
    if name == USUAL || !matches!(own.found, Ok(None)) {
        return own;
    }
    let mut shared = Read::at(machine, Path::new(SHARED).join(file), theme::read);
    if matches!(shared.found, Ok(None)) {
        shared.found = Err(vec![format!("there is no theme `{name}`")]);
    }
    shared
}

pub fn read(machine: &Machine) -> Files {
    let theme = Read::of(machine, "theme.kdl", theme::read_choice);
    Files {
        worn: worn(machine, &theme),
        theme,
        bach: Read::of(machine, "config.kdl", bach_config::read),
        wm: Read::or_the_default(machine, "wm.kdl", bach_config::wm::read),
        power: Read::of(machine, "power.kdl", bach_config::power::read),
        autoname: Read::of(machine, "autoname.kdl", bach_config::autoname::read),
    }
}

impl Files {
    pub fn settings(&self) -> Option<Settings> {
        let found = self.bach.found.as_ref().ok()?;
        Some(found.clone().unwrap_or_default())
    }

    pub fn lock(&self) -> Option<&Locking> {
        match &self.bach.found {
            Ok(Some(settings)) => Some(&settings.lock),
            Ok(None) => Some(&Locking::Unsaid),
            Err(_) => None,
        }
    }

    pub fn theme_is_broken(&self) -> bool {
        self.theme.found.is_err() || self.worn.found.is_err()
    }

    fn has_own_wm_kdl(&self, machine: &Machine) -> bool {
        self.wm.path == machine.config_home().join("bach/wm.kdl")
    }

    fn manager(&self) -> Option<Command> {
        match &self.bach.found {
            Ok(Some(settings)) => settings.window_manager.command(),
            Ok(None) => Manager::Usual.command(),
            Err(_) => None,
        }
    }

    pub fn runs_bach_wm(&self) -> bool {
        self.manager()
            .is_some_and(|command| last_part(&command.program) == BACH_WM)
    }

    pub fn names_bach_wm_alone(&self) -> bool {
        self.manager()
            .is_some_and(|command| command.program == BACH_WM)
    }

    pub fn started_with_bach(&self) -> Vec<Vec<String>> {
        let Some(wm) = self.wm.values().filter(|_| self.runs_bach_wm()) else {
            return Vec::new();
        };
        [&wm.autostart, &wm.autostart_always]
            .into_iter()
            .flatten()
            .cloned()
            .collect()
    }

    fn started_later(&self) -> Vec<Vec<String>> {
        let Some(wm) = self.wm.values().filter(|_| self.runs_bach_wm()) else {
            return Vec::new();
        };
        let bound = wm.modes.iter().flat_map(|mode| &mode.lines);
        let bound = bound.filter_map(|line| match &line.key {
            KeyLine::Bind {
                action: Action::Run(words) | Action::RunWhileLocked(words),
                ..
            } => Some(words.clone()),
            _ => None,
        });
        wm.scratchpads.values().cloned().chain(bound).collect()
    }

    pub fn started_by_bach_wm(&self) -> Vec<Vec<String>> {
        let mut commands = self.started_with_bach();
        commands.extend(self.started_later());
        commands
    }
}

fn words(command: &Command) -> Vec<String> {
    std::iter::once(command.program.clone())
        .chain(command.args.iter().cloned())
        .collect()
}

pub fn program_of(command: &[String], home: &Path) -> Option<String> {
    let (first, rest) = command.split_first()?;
    let [flag, script, ..] = rest else {
        return Some(first.clone());
    };
    if !SHELLS.contains(&last_part(first)) || flag != "-c" {
        return Some(first.clone());
    }
    let mut parts = script.split_whitespace();
    let mut part = parts.next()?;
    if part == "exec" {
        part = parts.next()?;
    }
    let plain = part
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_./~+-@".contains(c));
    if !plain || OF_THE_SHELL.contains(&part) {
        return None;
    }
    match part.strip_prefix("~/") {
        Some(rest) => home.join(rest).to_str().map(str::to_string),
        None if part.contains('~') || (part.contains('/') && !part.starts_with('/')) => None,
        None => Some(part.to_string()),
    }
}

fn not_there(machine: &Machine, commands: &[Vec<String>]) -> Vec<String> {
    let home = machine.home();
    let mut missing: Vec<String> = commands
        .iter()
        .filter_map(|command| program_of(command, &home))
        .filter(|program| machine.program(program).is_none())
        .map(|program| format!("`{program}`"))
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

fn quoted(word: &str) -> String {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || b"/._-+,:@%=".contains(&byte);
    if !word.is_empty() && word.bytes().all(is_plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

fn bach_wm_s_own_check(machine: &Machine, files: &Files) -> Option<Finding> {
    let path = &files.wm.path;
    let manager = files.manager().filter(|_| files.runs_bach_wm());
    let program = manager
        .filter(|_| !files.names_bach_wm_alone())
        .map(|command| command.program)
        .or_else(|| machine.bach_wm());
    let is_own = files.has_own_wm_kdl(machine);
    let checks = match path.to_str() {
        Some(shown) if !is_own => format!("{BACH_WM} check {}", quoted(shown)),
        _ => format!("{BACH_WM} check"),
    };
    if files.wm.values().is_none() {
        return files.wm.finding(&checks);
    }
    let shown = path.to_str()?;
    let Some(program) = program else {
        return Some(Finding::not_checked(told!(
            "whether `{BACH_WM}` takes {shown}: `{BACH_WM}` is not installed"
        )));
    };
    let unclear = |why: &str| {
        Some(Finding::not_checked(told!(
            "whether `{program}` takes {shown}: {why}"
        )))
    };
    match machine.runs_to_its_end(&program, &["check", shown]) {
        Ok((Some(0), _)) => files.wm.finding(&checks),
        Ok((Some(1), _)) => Some(
            Finding::problem(told!("`{program} check` refuses {shown}")).fixed_by(format!(
                "run `{} check {}`, which says why",
                quoted(&program),
                quoted(shown)
            )),
        ),
        Ok(_) => unclear("`bach-wm check` did not end as it should"),
        Err(why) => unclear(&why),
    }
}

fn bar(machine: &Machine, files: &Files) -> Option<Finding> {
    let shipped = |name: &str| format!("{DESKTOP}/{name}");
    let is_asked = files.wm.values().is_some()
        && files.has_own_wm_kdl(machine)
        && files.runs_bach_wm()
        && machine.is_there(Path::new(&shipped("bar.jsonc")));
    let commands = files.started_with_bach();
    let mut parts = commands
        .iter()
        .flatten()
        .flat_map(|word| word.split(|c: char| !c.is_ascii_alphanumeric() && c != '-'));
    let has_one = parts.any(|part| BARS.contains(&part))
        || (machine.processes.iter()).any(|one| BARS.contains(&one.name()));
    (is_asked && !has_one).then(|| {
        Finding::warning(
            "your own wm.kdl starts no bar, and it counts instead of the settings of bach-desktop",
        )
        .fixed_by(format!(
            "add the line `autostart \"waybar\" \"--config\" \"{}\" \"--style\" \"{}\"` to it",
            shipped("bar.jsonc"),
            shipped("bar.css")
        ))
    })
}

fn named_programs(machine: &Machine, files: &Files) -> Vec<Finding> {
    let mut findings = Vec::new();
    let of = |command: &Option<Command>| {
        let commands: Vec<Vec<String>> = command.iter().map(words).collect();
        not_there(machine, &commands).pop()
    };
    let manager = if files.names_bach_wm_alone() {
        (machine.bach_wm().is_none()).then(|| format!("`{BACH_WM}`"))
    } else {
        of(&files.manager())
    };
    if let Some(program) = manager {
        findings.push(
            Finding::problem(told!("the window manager {program} is not installed"))
                .fixed_by("install it, or name another one in the `window-manager` line"),
        );
    }
    let settings = files.bach.values();
    if let Some(program) = settings.and_then(|settings| of(&settings.emergency_terminal)) {
        findings.push(
                Finding::warning(told!(
                    "the emergency terminal {program} of config.kdl is not installed, so Ctrl+Alt+Shift+Return opens nothing"
                ))
                .fixed_by("install it, or name another one in the `emergency-terminal` line"),
            );
    }
    let with_bach = not_there(machine, &files.started_with_bach());
    if !with_bach.is_empty() {
        findings.push(
            Finding::warning(told!(
                "wm.kdl starts programs that are not installed: {}",
                with_bach.join(", ")
            ))
            .fixed_by("install them, or take their `autostart` lines out"),
        );
    }
    let later = not_there(machine, &files.started_later());
    if !later.is_empty() {
        findings.push(
            Finding::warning(told!(
                "keys or scratchpads of wm.kdl start programs that are not installed: {}",
                later.join(", ")
            ))
            .fixed_by("install them, or take their lines out"),
        );
    }
    findings.extend(terminal(machine, files));
    let home = machine.home();
    let of_wm: Vec<Vec<String>> = files
        .started_with_bach()
        .into_iter()
        .chain(files.started_later())
        .collect();
    let unclear = of_wm
        .iter()
        .filter(|command| program_of(command, &home).is_none())
        .count();
    if findings.is_empty() && files.runs_bach_wm() {
        findings.push(
            Finding::fine(if of_wm.len() > unclear {
                "the window manager, the terminal and the programs that wm.kdl starts are installed"
            } else {
                "the window manager and the terminal are installed"
            })
            .in_short("programs installed"),
        );
    }
    if unclear > 0 {
        findings.push(Finding::not_checked(told!(
            "{unclear} shell commands of wm.kdl: they do not tell plainly which program they start"
        )));
    }
    findings
}

fn terminal(machine: &Machine, files: &Files) -> Option<Finding> {
    if !files.runs_bach_wm() || files.wm.found.is_err() {
        return None;
    }
    let named = files.wm.values().and_then(|wm| wm.terminal.clone());
    let by_variable = machine
        .word("TERMINAL")
        .map(|text| text.split_whitespace().map(str::to_string).collect());
    let usual = || vec![TERMINALS.map(str::to_string).to_vec()];
    let choices: Vec<Vec<String>> = match named.or(by_variable) {
        Some(terminal) => vec![terminal],
        None => usual()
            .into_iter()
            .flatten()
            .map(|name| vec![name])
            .collect(),
    };
    let missing = not_there(machine, &choices);
    (missing.len() == choices.len()).then(|| {
        Finding::problem(told!(
            "no terminal can open: {} is not installed",
            missing.join(" or ")
        ))
        .fixed_by("install one, or name yours in the `terminal` line of wm.kdl")
    })
}

pub fn findings(machine: &Machine, files: &Files) -> Vec<Finding> {
    let bach = files.bach.finding("bachctl config check");
    let mut findings = vec![bach.unwrap_or_else(|| {
        Finding::fine(told!(
            "there is no {}, so Bach goes by its built-in settings",
            files.bach.path.display()
        ))
        .in_short("no config.kdl")
    })];
    let named = files.bach.values();
    if named.is_some_and(|settings| settings.window_manager == Manager::Nobody) {
        findings.push(
            Finding::warning("config.kdl says `window-manager none`, so windows are not tiled")
                .fixed_by("take that line out to have bach-wm"),
        );
    }
    findings.extend(bach_wm_s_own_check(machine, files));
    findings.extend(files.autoname.finding("bach-wm-autoname check"));
    findings.extend(files.theme.finding("bach-theme check"));
    findings.extend(files.worn.finding("bach-theme check"));
    findings.extend(bar(machine, files));
    findings.extend(files.power.finding("bach-power check"));
    findings.extend(named_programs(machine, files));
    findings
}

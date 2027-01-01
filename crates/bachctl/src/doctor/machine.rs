use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use bach_status::Status;
use rustix::fs::{Access, access};

use super::checked::{self, Answer};
use super::settings::BACH_WM;
use super::{Finding, lock};
use crate::{
    DONE, O_NONBLOCK, WAIT, beside, read_answer, silent, status_told, the_one_running, within,
};

const BINARY: [u8; 4] = *b"\x7fELF";
const TOOL_WITHIN: Duration = Duration::from_secs(3);
const TOOL_IN_ALL: Duration = Duration::from_secs(6);
const LOOK_AGAIN: Duration = Duration::from_millis(1);
const LARGEST_FILE: u64 = 16 * 1024 * 1024;
const LARGEST_ANSWER: u64 = 1024 * 1024;
const DELETED: &str = " (deleted)";
const LOCK_CHECK: &str = "lock check\n";
const SOON: Duration = Duration::from_secs(1);
const CHECKED_WITHIN: Duration = Duration::from_secs(50);
const STILL_ASKS: &str =
    "bachctl: Bach asks whether the next lock would work; that can take up to 45 seconds";
const PACKAGED: &str = "/usr/bin";
const TEMPLATES: &str = "/usr/share/bach/templates";
const RUNS_NOT: &str = "no Bach runs";
pub const ABOVE_MOST: usize = 32;
const INIT: u32 = 1;
const MOST_REPORTS: u32 = 1_000;
const NO_LOCK: &str = "by the settings that it runs with, Bach locks nothing by itself";

pub type Variables = BTreeMap<OsString, OsString>;

#[derive(Debug, Clone)]
pub struct Seen {
    pub pid: u32,
    pub socket: PathBuf,
    pub status: Result<Status, String>,
    pub asked: Option<Result<String, String>>,
}

impl Seen {
    fn on(pid: u32, socket: PathBuf) -> Seen {
        let told = || status_told(&socket, WAIT);
        let before = told();
        let asks = before.as_ref().is_ok_and(lock::may_lock);
        let checked = asks.then(|| lock_checked(&socket, SOON, CHECKED_WITHIN));
        let (status, asked) = match checked {
            None => (before, None),
            Some(Ok(Answer { who, status })) => (Ok(status), Some(Ok(who))),
            Some(Err(why)) => (told(), Some(Err(why))),
        };
        Seen {
            pid,
            socket,
            status,
            asked,
        }
    }
}

fn lock_checked(socket: &Path, soon: Duration, within: Duration) -> Result<Answer, String> {
    let to = socket.to_path_buf();
    let told = beside(move || read_answer(&to, LOCK_CHECK, DONE))?;
    let hears = |wait| told.recv_timeout(wait).ok();
    let says = || eprintln!("{STILL_ASKS}");
    let text = patiently(soon, within, hears, says);
    checked::answer(&text.unwrap_or_else(|| Err(silent(socket, within)))?)
}

fn patiently<T>(
    soon: Duration,
    within: Duration,
    mut hears: impl FnMut(Duration) -> Option<T>,
    says: impl FnOnce(),
) -> Option<T> {
    let until = Instant::now() + within;
    hears(soon).or_else(|| {
        says();
        hears(until.saturating_duration_since(Instant::now()))
    })
}

#[derive(Debug, Clone)]
pub enum Bach {
    Runs(Box<Seen>),
    RunsNot,
    Unclear(String),
}

#[derive(Debug, Clone)]
pub struct Process {
    pub pid: u32,
    pub words: Vec<String>,
    pub exe: Option<PathBuf>,
    pub replaced: bool,
}

impl Process {
    pub fn name(&self) -> &str {
        self.words
            .first()
            .and_then(|word| word.split(' ').next())
            .map(last_part)
            .unwrap_or_default()
    }
}

pub enum Package {
    Pipewire,
    Wireplumber,
    Portal,
    PortalWlr,
    PortalGtk,
    PipewirePulse,
    PowerProfiles,
    QtGtk,
    Slurp,
    Xwayland,
    Satellite,
    UPower,
}

impl Package {
    fn names(&self) -> [&'static str; 3] {
        match self {
            Package::Pipewire => ["pipewire"; 3],
            Package::Wireplumber => ["wireplumber"; 3],
            Package::Portal => ["xdg-desktop-portal"; 3],
            Package::PortalWlr => ["xdg-desktop-portal-wlr"; 3],
            Package::PortalGtk => ["xdg-desktop-portal-gtk"; 3],
            Package::PipewirePulse => ["pipewire-pulse", "pipewire-pulse", "pipewire-pulseaudio"],
            Package::PowerProfiles => [
                "power-profiles-daemon",
                "power-profiles-daemon",
                "tuned-ppd",
            ],
            Package::QtGtk => ["qt6-base", "qt6-gtk-platformtheme", "qt6-qtbase-gui"],
            Package::Slurp => ["slurp"; 3],
            Package::Xwayland => ["xorg-xwayland", "xwayland", "xorg-x11-server-Xwayland"],
            Package::Satellite => ["xwayland-satellite"; 3],
            Package::UPower => ["upower"; 3],
        }
    }
}

pub struct Machine {
    root: PathBuf,
    own: Variables,
    of_bach: Option<Variables>,
    uid: u32,
    waited: RefCell<BTreeMap<String, Duration>>,
    pub bach: Bach,
    pub processes: Vec<Process>,
    pub of_others: Vec<Process>,
}

fn too_slow(tool: &str) -> String {
    format!("`{tool}` did not answer in time")
}

pub fn last_part(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn variables(bytes: &[u8]) -> Variables {
    bytes
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            let at = entry.iter().position(|byte| *byte == b'=')?;
            let (name, value) = entry.split_at(at);
            let value = value.get(1..)?;
            Some((
                OsString::from_vec(name.to_vec()),
                OsString::from_vec(value.to_vec()),
            ))
        })
        .collect()
}

impl Machine {
    pub fn this_one(given: Option<PathBuf>) -> Machine {
        let own: Variables = std::env::vars_os().collect();
        let uid = rustix::process::getuid().as_raw();
        let bach = found(given, &own, uid);
        Machine::new(PathBuf::from("/"), own, uid, bach)
    }

    pub fn new(root: PathBuf, own: Variables, uid: u32, bach: Bach) -> Machine {
        let mut machine = Machine {
            root,
            own,
            of_bach: None,
            uid,
            waited: RefCell::default(),
            bach,
            processes: Vec::new(),
            of_others: Vec::new(),
        };
        (machine.processes, machine.of_others) = machine.running();
        machine.of_bach = machine.seen().and_then(|seen| machine.told(seen.pid));
        machine
    }

    pub fn seen(&self) -> Option<&Seen> {
        match &self.bach {
            Bach::Runs(seen) => Some(seen),
            Bach::RunsNot | Bach::Unclear(_) => None,
        }
    }

    pub fn hidden(&self) -> Option<String> {
        let seen = self.seen().filter(|_| self.of_bach.is_none())?;
        Some(format!(
            "the variables of the running Bach cannot be read (/proc/{}/environ), so its folders and programs are not known",
            seen.pid
        ))
    }

    pub fn status(&self) -> Option<&Status> {
        self.seen()?.status.as_ref().ok()
    }

    pub fn runs_no_bach(&self) -> bool {
        matches!(self.bach, Bach::RunsNot)
    }

    fn no_status(&self) -> Option<&str> {
        match &self.bach {
            Bach::Runs(seen) => seen.status.as_ref().err().map(String::as_str),
            Bach::RunsNot => Some(RUNS_NOT),
            Bach::Unclear(why) => Some(why),
        }
    }

    pub fn without_bach(&self, what: &'static str) -> Finding {
        let why = self.no_status().unwrap_or(RUNS_NOT);
        Finding::not_known(what, why)
    }

    pub fn lock_check_failed(&self) -> bool {
        let asked = self.seen().and_then(|seen| seen.asked.as_ref());
        asked.is_some_and(Result::is_err)
    }

    pub fn lock_asked(&self) -> Result<String, String> {
        if let Some(why) = self.no_status() {
            return Err(why.to_string());
        }
        let asked = self.seen().and_then(|seen| seen.asked.clone());
        asked.unwrap_or_else(|| Err(NO_LOCK.to_string()))
    }

    pub fn display(&self) -> Option<&str> {
        let (name, _) = self.status()?.wayland.as_ref()?;
        Some(name)
    }

    pub fn parent_of(&self, pid: u32) -> Result<Option<&Process>, String> {
        let told = self.text(&PathBuf::from(format!("/proc/{pid}/status")));
        let mut told = told.iter().flat_map(|told| told.lines());
        let parent = told.find_map(|line| line.strip_prefix("PPid:"));
        let parent = parent.and_then(|parent| parent.trim().parse().ok());
        let parent: u32 =
            parent.ok_or_else(|| format!("/proc/{pid}/status does not say what started it"))?;
        let mut running = self.processes.iter().chain(&self.of_others);
        match running.find(|one| one.pid == parent) {
            None if parent > INIT => Err(format!("process {parent} cannot be seen")),
            found => Ok(found),
        }
    }

    pub fn told(&self, pid: u32) -> Option<Variables> {
        let path = PathBuf::from(format!("/proc/{pid}/environ"));
        let told = variables(&self.read(&path).ok()??);
        (!told.is_empty()).then_some(told)
    }

    pub fn is_of(&self, seen: &Seen, process: &Process) -> bool {
        let told = self.told(process.pid).unwrap_or_default();
        let socket = told.get(std::ffi::OsStr::new("BACH_SOCKET"));
        socket.is_some_and(|path| path == seen.socket.as_os_str())
    }

    pub fn is_below(&self, seen: &Seen, process: &Process) -> bool {
        let above = |pid: &u32| Some(self.parent_of(*pid).ok()??.pid);
        let mut above = std::iter::successors(Some(process.pid), above).take(ABOVE_MOST);
        above.any(|pid| pid == seen.pid)
    }

    pub fn var(&self, name: &str) -> Option<&OsString> {
        self.of_bach
            .as_ref()
            .unwrap_or(&self.own)
            .get(std::ffi::OsStr::new(name))
            .filter(|value| !value.is_empty())
    }

    pub fn console_of_bach(&self) -> Option<u32> {
        let told = self.of_bach.as_ref()?;
        let number = told.get(std::ffi::OsStr::new("XDG_VTNR"))?;
        number.to_str()?.parse().ok()
    }

    pub fn word(&self, name: &str) -> Option<&str> {
        self.var(name)?.to_str()
    }

    fn folder(&self, name: &str) -> Option<PathBuf> {
        self.var(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    }

    pub fn home(&self) -> PathBuf {
        self.folder("HOME").unwrap_or_else(|| PathBuf::from("/"))
    }

    pub fn config_home(&self) -> PathBuf {
        self.folder("XDG_CONFIG_HOME")
            .unwrap_or_else(|| self.home().join(".config"))
    }

    pub fn data_home(&self) -> PathBuf {
        self.folder("XDG_DATA_HOME")
            .unwrap_or_else(|| self.home().join(".local/share"))
    }

    pub fn state_home(&self) -> PathBuf {
        self.folder("XDG_STATE_HOME")
            .unwrap_or_else(|| self.home().join(".local/state"))
    }

    pub fn runtime(&self) -> PathBuf {
        self.folder("XDG_RUNTIME_DIR")
            .unwrap_or_else(|| runtime_of(self.uid))
    }

    fn folders(&self, name: &str, usual: &str) -> Vec<PathBuf> {
        let usual = OsString::from(usual);
        std::env::split_paths(self.var(name).unwrap_or(&usual))
            .filter(|path| path.is_absolute())
            .collect()
    }

    pub fn config_folders(&self) -> Vec<PathBuf> {
        let mut folders = vec![self.config_home()];
        folders.extend(self.folders("XDG_CONFIG_DIRS", "/etc/xdg"));
        folders
    }

    pub fn data_folders(&self) -> Vec<PathBuf> {
        let mut folders = vec![self.data_home()];
        folders.extend(self.folders("XDG_DATA_DIRS", "/usr/local/share:/usr/share"));
        folders
    }

    fn at(&self, path: &Path) -> PathBuf {
        self.root.join(path.strip_prefix("/").unwrap_or(path))
    }

    pub fn is_there(&self, path: &Path) -> bool {
        self.at(path).exists()
    }

    pub fn names_in(&self, folder: &Path) -> Vec<String> {
        std::fs::read_dir(self.at(folder))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect()
    }

    pub fn lists(&self, folder: &Path) -> Result<Vec<PathBuf>, String> {
        let unread =
            |error: std::io::Error| format!("{} cannot be read: {error}", folder.display());
        let entries = match std::fs::read_dir(self.at(folder)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(unread(error)),
        };
        let mut paths = Vec::new();
        for entry in entries {
            paths.push(folder.join(entry.map_err(unread)?.file_name()));
        }
        paths.sort_unstable();
        Ok(paths)
    }

    pub fn account(&self) -> Result<Option<String>, String> {
        let file = Path::new("/etc/passwd");
        let told = self.read(file)?;
        let told = told.ok_or_else(|| format!("there is no {}", file.display()))?;
        let uid = self.uid.to_string();
        let own = String::from_utf8_lossy(&told).lines().find_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?;
            (fields.nth(1)? == uid).then(|| name.to_string())
        });
        Ok(own)
    }

    pub fn may_read(&self, path: &Path) -> bool {
        access(self.at(path), Access::READ_OK).is_ok()
    }

    pub fn may_open(&self, path: &Path) -> bool {
        OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(O_NONBLOCK)
            .open(self.at(path))
            .is_ok()
    }

    pub fn read(&self, path: &Path) -> Result<Option<Vec<u8>>, String> {
        let unread = |error: std::io::Error| format!("{} cannot be read: {error}", path.display());
        let opened = OpenOptions::new()
            .read(true)
            .custom_flags(O_NONBLOCK)
            .open(self.at(path));
        let file = match opened {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(unread(error)),
        };
        if !file.metadata().map_err(unread)?.is_file() {
            return Err(format!("{} is not a file", path.display()));
        }
        let mut bytes = Vec::new();
        file.take(LARGEST_FILE)
            .read_to_end(&mut bytes)
            .map_err(unread)?;
        Ok(Some(bytes))
    }

    pub fn text(&self, path: &Path) -> Option<String> {
        let bytes = self.read(path).ok()??;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub fn keeps(&self, folder: &Path, report: &str) -> Result<PathBuf, String> {
        let mut number = 1_u32;
        loop {
            let path = folder.join(match number {
                1 => "bach-report.txt".to_string(),
                number => format!("bach-report-{number}.txt"),
            });
            let new = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(self.at(&path));
            match new.and_then(|mut file| file.write_all(report.as_bytes())) {
                Ok(()) => return Ok(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists && number < MOST_REPORTS => {
                    number = number.saturating_add(1);
                }
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
        }
    }

    pub fn runs(&self, path: &Path) -> bool {
        std::fs::metadata(self.at(path))
            .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
    }

    pub fn program(&self, name: &str) -> Option<PathBuf> {
        if name.contains('/') {
            let path = PathBuf::from(name);
            return (path.is_absolute() && self.runs(&path)).then_some(path);
        }
        self.folders("PATH", "/usr/local/bin:/usr/bin:/bin")
            .into_iter()
            .map(|folder| folder.join(name))
            .find(|path| self.runs(path))
    }

    fn is_a_binary(&self, path: &Path) -> bool {
        let opened = OpenOptions::new()
            .read(true)
            .custom_flags(O_NONBLOCK)
            .open(self.at(path));
        let Ok(mut file) = opened else {
            return false;
        };
        let mut begins = [0; BINARY.len()];
        file.metadata().is_ok_and(|found| found.is_file())
            && file.read_exact(&mut begins).is_ok()
            && begins == BINARY
    }

    pub fn bach_wm(&self) -> Option<String> {
        let installed = self.program(BACH_WM);
        let beside = self.folder_of_bach().map(|folder| folder.join(BACH_WM));
        match beside.filter(|file| installed.as_ref() != Some(file) && self.is_a_binary(file)) {
            Some(file) if self.runs(&file) => file.to_str().map(str::to_string),
            Some(_) => None,
            None => installed.map(|_| BACH_WM.to_string()),
        }
    }

    pub fn lies_in(&self, program: &Path) -> Option<PathBuf> {
        let root = self.root.canonicalize().ok()?;
        let itself = self.at(program).canonicalize().ok()?;
        let folder = itself.strip_prefix(root).ok()?.parent()?;
        Some(Path::new("/").join(folder))
    }

    pub fn folder_of_the_bach_that_runs(&self) -> Option<PathBuf> {
        let seen = self.seen()?;
        let bach = self.processes.iter().find(|one| one.pid == seen.pid)?;
        Some(bach.exe.as_ref()?.parent()?.to_path_buf())
    }

    pub fn folder_of_the_installed_bach(&self) -> Option<PathBuf> {
        self.lies_in(&self.program("bach")?)
    }

    fn folder_of_bach(&self) -> Option<PathBuf> {
        self.folder_of_the_bach_that_runs()
            .or_else(|| self.folder_of_the_installed_bach())
    }

    pub fn is_packaged(&self) -> bool {
        self.folder_of_bach()
            .is_some_and(|folder| folder == Path::new(PACKAGED))
            && self.is_there(Path::new(TEMPLATES))
    }

    pub fn mends(&self, by_hand: &str) -> String {
        if self.is_packaged() {
            "install Bach again".to_string()
        } else {
            format!("in Bach's source folder: {by_hand}")
        }
    }

    pub fn os_release(&self) -> String {
        self.text(Path::new("/etc/os-release"))
            .or_else(|| self.text(Path::new("/usr/lib/os-release")))
            .unwrap_or_default()
    }

    pub fn installs(&self, package: &Package) -> String {
        let [arch, debian, fedora] = package.names();
        let about = self.os_release();
        let kinds: Vec<&str> = about
            .lines()
            .filter_map(|line| {
                line.strip_prefix("ID=")
                    .or_else(|| line.strip_prefix("ID_LIKE="))
            })
            .flat_map(|value| value.trim_matches(['"', '\'']).split(' '))
            .collect();
        let is = |kind: &str| kinds.contains(&kind);
        if is("arch") {
            format!("sudo pacman -S {arch}")
        } else if is("debian") || is("ubuntu") {
            format!("sudo apt install {debian}")
        } else if is("fedora") {
            format!("sudo dnf install {fedora}")
        } else {
            format!("install the package `{arch}`")
        }
    }

    pub fn asks(&self, tool: &str, words: &[&str]) -> Result<String, String> {
        match self.runs_to_its_end(tool, words)? {
            (Some(0), told) => Ok(told),
            _ => Err(format!("`{tool} {}` failed", words.join(" "))),
        }
    }

    pub fn runs_to_its_end(
        &self,
        tool: &str,
        words: &[&str],
    ) -> Result<(Option<i32>, String), String> {
        let waited = self.waited.borrow().get(tool).copied();
        let waited = waited.unwrap_or_default();
        let within = TOOL_WITHIN.min(TOOL_IN_ALL.saturating_sub(waited));
        if within.is_zero() {
            return Err(too_slow(tool));
        }
        let since = Instant::now();
        let answer = self.runs_within(within, tool, words);
        let waited = waited + since.elapsed();
        self.waited.borrow_mut().insert(tool.to_string(), waited);
        answer
    }

    fn runs_within(
        &self,
        within: Duration,
        tool: &str,
        words: &[&str],
    ) -> Result<(Option<i32>, String), String> {
        let program = self
            .program(tool)
            .ok_or_else(|| format!("`{tool}` is not installed"))?;
        let mut command = Command::new(self.at(&program));
        command
            .args(words)
            .env("LC_ALL", "C")
            .env("XDG_RUNTIME_DIR", self.runtime())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for name in ["DBUS_SESSION_BUS_ADDRESS", "HOME", "XDG_CONFIG_HOME"] {
            match self.var(name) {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("`{tool}` cannot be started: {error}"))?;
        let (tell, told) = sync_channel(1);
        if let Some(out) = child.stdout.take() {
            let reads = std::thread::Builder::new().spawn(move || {
                let mut bytes = Vec::new();
                let read = out.take(LARGEST_ANSWER).read_to_end(&mut bytes);
                let _ = tell.send(read.map(|_| bytes));
            });
            if let Err(error) = reads {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("`{tool}` cannot be heard: {error}"));
            }
        }
        let until = Instant::now() + within;
        let answer = told.recv_timeout(within);
        while answer.is_ok() && Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
            std::thread::sleep(LOOK_AGAIN);
        }
        let _ = child.kill();
        let ended = child.wait();
        let bytes = answer
            .map_err(|_| too_slow(tool))?
            .map_err(|error| format!("`{tool}` cannot be heard: {error}"))?;
        let code = ended.ok().and_then(|status| status.code());
        Ok((code, String::from_utf8_lossy(&bytes).into_owned()))
    }

    fn running(&self) -> (Vec<Process>, Vec<Process>) {
        let mut pids: Vec<u32> = self
            .names_in(Path::new("/proc"))
            .iter()
            .filter_map(|name| name.parse().ok())
            .collect();
        pids.sort_unstable();
        let (own, others): (Vec<_>, Vec<_>) = pids
            .into_iter()
            .filter_map(|pid| self.process(pid))
            .partition(|(owner, _)| *owner == self.uid);
        let processes = |found: Vec<(u32, Process)>| found.into_iter().map(|(_, one)| one);
        (processes(own).collect(), processes(others).collect())
    }

    fn process(&self, pid: u32) -> Option<(u32, Process)> {
        let folder = PathBuf::from(format!("/proc/{pid}"));
        let owner = std::fs::metadata(self.at(&folder)).ok()?.uid();
        let words = self.text(&folder.join("cmdline"))?;
        let words: Vec<String> = words
            .split('\0')
            .filter(|word| !word.is_empty())
            .map(str::to_string)
            .collect();
        let exe = std::fs::read_link(self.at(&folder.join("exe"))).ok();
        let whole = exe.as_ref().map(|exe| exe.as_os_str().as_bytes());
        let kept = whole.and_then(|whole| whole.strip_suffix(DELETED.as_bytes()));
        let replaced = kept.is_some();
        let exe = kept
            .map(|kept| PathBuf::from(OsString::from_vec(kept.to_vec())))
            .or(exe);
        let process = Process {
            pid,
            words,
            exe,
            replaced,
        };
        (!process.words.is_empty()).then_some((owner, process))
    }
}

fn runtime_of(uid: u32) -> PathBuf {
    PathBuf::from(format!("/run/user/{uid}"))
}

fn found(given: Option<PathBuf>, own: &Variables, uid: u32) -> Bach {
    let runtime = own
        .get(std::ffi::OsStr::new("XDG_RUNTIME_DIR"))
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| runtime_of(uid));
    let here = own
        .get(std::ffi::OsStr::new("WAYLAND_DISPLAY"))
        .and_then(|name| name.to_str())
        .map(|name| runtime.join(format!("bach-{name}.sock")))
        .filter(|path| path.exists());
    if let Some(socket) = given {
        return answers(socket, true);
    }
    if let Some(socket) = here
        && let found @ (Bach::Runs(_) | Bach::Unclear(_)) = answers(socket, false)
    {
        return found;
    }
    match the_one_running(runtime) {
        Ok(socket) => answers(socket, false),
        Err(why) => Bach::Unclear(why.replace('\n', " ")),
    }
}

fn answers(socket: PathBuf, named: bool) -> Bach {
    let tried = socket.clone();
    let holder = within(&socket, WAIT, move || {
        let stream = match UnixStream::connect(&tried) {
            Ok(stream) => stream,
            Err(error)
                if !named
                    && matches!(
                        error.kind(),
                        ErrorKind::NotFound | ErrorKind::ConnectionRefused
                    ) =>
            {
                return Ok(None);
            }
            Err(error) => return Err(format!("cannot reach {}: {error}", tried.display())),
        };
        rustix::net::sockopt::socket_peercred(stream.as_fd())
            .map(|holder| Some(holder.pid.as_raw_nonzero().get().unsigned_abs()))
            .map_err(|error| format!("cannot tell who holds {}: {error}", tried.display()))
    });
    match holder {
        Ok(None) => Bach::RunsNot,
        Ok(Some(pid)) => Bach::Runs(Box::new(Seen::on(pid, socket))),
        Err(why) => Bach::Unclear(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn a_slow_answer_is_told_of_once_and_waited_for_no_longer_than_the_limit() {
        let soon = Duration::from_millis(20);
        let within = Duration::from_secs(1);
        let mut waits = Vec::new();
        let mut told = 0;
        let hears = |wait| {
            waits.push(wait);
            std::thread::sleep(soon);
            None::<u8>
        };
        assert_eq!(patiently(soon, within, hears, || told += 1), None);
        assert_eq!((waits.len(), waits[0], told), (2, soon, 1));
        assert!(waits[1] <= within - soon, "{waits:?}");
        let at_once = patiently(soon, within, |_| Some(7), || unreachable!("it came"));
        assert_eq!(at_once, Some(7));
    }

    #[test]
    fn a_bach_that_is_silent_about_the_lock_is_given_up_on() {
        let folder = std::env::temp_dir().join(format!("bachctl-silent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bach-wayland-1.sock");
        let _silent = UnixListener::bind(&path).unwrap();
        let soon = Duration::from_millis(10);
        let why = lock_checked(&path, soon, soon * 5).unwrap_err();
        assert!(why.ends_with("did not answer within 0.05 seconds"), "{why}");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn bachctl_waits_longer_for_the_check_than_bach_does() {
        assert!(CHECKED_WITHIN > Duration::from_secs(45));
        assert!(STILL_ASKS.contains("up to 45 seconds"));
    }
}

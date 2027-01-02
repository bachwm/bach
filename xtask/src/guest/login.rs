mod asleep;

use std::fs::{self, File, Permissions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, chown};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use rustix::io::ioctl_fionread;

pub use self::asleep::{BACH_IN_MEMORY, goes_along, through_a_sleep};
use super::beneath::{GIVES_THE_KEYS_BACK, NOT_ITS_OWN, loud_settings};
use super::guarded::{ENTER, HASH, NOT_IT, PASSWORD, presses, types};
use super::keyboard::Keyboard;
use super::lock_screen::in_a_folder_of_its_own;
use super::locked::{EMERGENCY, LOCK_KEY, settings_of};
use super::managed::{children, starter_of};
use super::tried::answered;
use super::two_cards;
use super::{
    POLL, freeze, kernel_log, last_lines, left_behind, lit, mount, parse_state, plug, quiet,
    read_state, say, seat, send, stop,
};
use crate::greetd;
use crate::guarded::login::{COMMAND, GUARD as TOLD, SENT};
use crate::locker::{IN_A_FOLDER, SAID};

const PROGRAMS: &str = "/run/bach-vm-login";
const BESIDE: [&str; 3] = ["bach-guard", "bach-login", "bach-lock"];
const SCRIPT: (&str, &str) = (
    "bach-login-start",
    include_str!("../../../share/login/bach-login-start"),
);
const STAYS: (&str, &str) = (
    "stays",
    "#!/bin/sh\nexec >\"$HOME/said\" 2>&1\nid -un\ntty\nenv\n: >\"$HOME/began\"\nuntil [ -e \"$HOME/ends\" ]; do sleep 0.1; done\nrm -f \"$HOME/began\" \"$HOME/ends\"\n",
);
const LOCKS: (&str, &str) = (
    "locks",
    "#!/bin/sh\nexport XDG_RUNTIME_DIR=\"$HOME/run\"\nexec /run/bach-vm-login/bach --tty --for 120\n",
);
const SECOND: [&str; 4] = ["xtask", COMMAND, IN_A_FOLDER, "/var/lib/bach-login/second"];
const ASKS_AGAIN: &str = "auth required pam_stress.so\n";
const CODE: &str = "second7531";
const SLEPT: &str = "BACH_LOGIN_SLEPT=";
const ARCH: &str = include_str!("../../../share/pam.d/arch/bach-login");
const DEBIAN: &str = include_str!("../../../share/pam.d/debian/bach-login");
const OF_ARCH: &str = "/etc/pam.d/system-local-login";
const LOCK_SERVICE: &str = include_str!("../../../share/pam.d/bach-lock");
const ACCOUNTS: &str = "/run/bach-vm-accounts";
const SESSIONS: &str = "/usr/share/wayland-sessions";
const LOCAL_SESSIONS: &str = "/usr/local/share/wayland-sessions";
const SETTINGS: &str = "/etc/bach";
const STATE: &str = "/var/lib/bach-login";
const LOOKS: &str = "/var/lib/bach-looks";
const PICTURE: &[u8] = include_bytes!("../../../crates/bach-lock/tests/two-colours.jpg");
const PICTURE_BYTES: u64 = (256 * 160 + 3) * 3;
const SHOWS_THE_PICTURE: &str = "the login program got the picture of whoever logged in last";
const MONITORS: &str = "main-screen \"port:Virtual-3\"\noutput \"port:Virtual-3\" { scale 1.25 }\n";
const SCALED: &str = "place 2 scale_120 150 ";
const BOX: &str = "bach/blackbox";
const HOME: &str = "/run/bach-vm-person";
const SEATS: &str = "bach-vm-seats";
const GREETER: (&str, u32) = ("bach-vm-greeter", 61_987);
const PERSON: (&str, u32) = ("zilpzalp", 61_988);
const GREETD: &str = "/run/bach-vm-greetd";
const FAILURES: &str = "/run/faillock";
const CONSOLE: &str = "/dev/vcsa1";
const TERMINAL: &str = "/dev/tty1";
const NO_LOGIN: &str = "/run/nologin";
const LONG_AGO: &str = "1";
const MAIN: &str = " is the main screen";

const CORE: [&str; 2] = ["bach", "--login"];
const GUARD: [&str; 2] = ["bach-guard", "--login"];
const OWN: [&str; 1] = ["bach-login"];
const TEXT: [&str; 3] = ["bach-guard", "--login", "--text"];
const LOCKED: [&str; 4] = ["bach", "--tty", "--for", "120"];
const OURS: [&str; 5] = [
    "bach",
    "bach-guard",
    "bach-lock",
    "bach-login",
    "bach-login-start",
];
const HAS_THE_SCREENS: &str = "the login program has the screens";
const DESKTOP: &str = "XDG_SESSION_DESKTOP=";
const NOBODY: &str = "nobody can log in here";
const GIVES_UP: &str = "the login screen is given up";
const HAS_THE_LOCK: &str = "the lock program has the lock";
const ESCAPE: &str = "1";
const LETTER: &str = "30";
const LISTENS: u32 = 0x1_0000;
const KEY_LOG: &str = "WAYLAND_DEBUG=1";

const COMES_WITHIN: Duration = Duration::from_secs(40);
const HEARD_WITHIN: Duration = Duration::from_secs(20);
const HANGS_AT_LEAST: Duration = Duration::from_secs(20);
const HANGS_AT_MOST: Duration = Duration::from_secs(50);
const RESTS_FOR: Duration = Duration::from_millis(500);
const RESTS_WITH: u64 = 5;

fn until<T>(
    within: Duration,
    what: impl FnOnce() -> String,
    mut seen: impl FnMut() -> Result<Option<T>, String>,
) -> Result<T, String> {
    let started = Instant::now();
    loop {
        if let Some(seen) = seen()? {
            return Ok(seen);
        }
        if started.elapsed() > within {
            return Err(format!("{} within {} s", what(), within.as_secs()));
        }
        sleep(POLL);
    }
}

pub fn runs_as(cmdline: &str, words: &[&str]) -> bool {
    let mut told = cmdline.split_terminator('\0');
    let name = told.next().and_then(|name| name.rsplit('/').next());
    name == words.first().copied() && told.eq(words.iter().skip(1).copied())
}

pub fn is_ours(cmdline: &str) -> bool {
    let words = cmdline.split_terminator('\0').take(2);
    let mut names = words.filter_map(|word| word.rsplit('/').next());
    names.any(|name| OURS.contains(&name))
}

fn processes() -> Result<impl Iterator<Item = u32>, String> {
    let entries = fs::read_dir("/proc").map_err(|e| format!("cannot list /proc: {e}"))?;
    Ok(entries.filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok()))
}

fn that_run(words: &[&str]) -> Result<Vec<u32>, String> {
    Ok(processes()?.filter(|pid| is_one(*pid, words)).collect())
}

fn left_by(whose: Option<u32>) -> Result<Vec<String>, String> {
    let processes = processes()?.filter_map(|pid| {
        let folder = PathBuf::from(format!("/proc/{pid}"));
        let owner = fs::metadata(&folder).ok()?.uid();
        let line = fs::read_to_string(folder.join("cmdline")).ok()?;
        let is_left = is_ours(&line) && whose.is_none_or(|whose| whose == owner);
        is_left.then(|| format!("{pid} {}", line.replace('\0', " ").trim_end()))
    });
    let table = fs::read_to_string("/proc/net/unix")
        .map_err(|e| format!("cannot read the list of sockets: {e}"))?;
    let sockets = listening(&table, |_, name| name.starts_with(HOME));
    Ok(processes.chain(sockets).collect())
}

fn nothing_is_left(whose: Option<u32>, when: &str) -> Result<(), String> {
    let mut left = Vec::new();
    let gone = until(HEARD_WITHIN, String::new, || {
        left = left_by(whose)?;
        Ok(left.is_empty().then_some(()))
    });
    gone.map_err(|_| format!("{when}: this is left of it: {}", left.join(", ")))
}

fn is_one(pid: u32, words: &[&str]) -> bool {
    fs::read_to_string(format!("/proc/{pid}/cmdline")).is_ok_and(|line| runs_as(&line, words))
}

fn wrote(path: &Path, text: &str, mode: u32) -> Result<(), String> {
    fs::write(path, text)
        .and_then(|()| fs::set_permissions(path, Permissions::from_mode(mode)))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn folder(path: &str) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| format!("cannot create {path}: {e}"))
}

fn owned(path: &Path, (_, id): (&str, u32), mode: u32) -> Result<(), String> {
    chown(path, Some(id), Some(id))
        .and_then(|()| fs::set_permissions(path, Permissions::from_mode(mode)))
        .map_err(|e| format!("cannot give {} away: {e}", path.display()))
}

fn service_is(more: &str) -> Result<(), String> {
    let ours = match Path::new(OF_ARCH).exists() {
        true => ARCH,
        false => DEBIAN,
    };
    let service = Path::new(ACCOUNTS).join("pam.d/bach-login");
    wrote(&service, &format!("{ours}{more}"), 0o644)
}

fn session_is((name, _): (&str, &str)) -> Result<(), String> {
    let entry =
        format!("[Desktop Entry]\nName=Trial\nExec={PROGRAMS}/{name}\nDesktopNames=Trial\n");
    wrote(&Path::new(SESSIONS).join("trial.desktop"), &entry, 0o644)
}

fn accounts() -> Result<(), String> {
    folder(ACCOUNTS)?;
    let services = Path::new(ACCOUNTS).join("pam.d");
    quiet(
        Command::new("cp")
            .args(["-rL", "/etc/pam.d"])
            .arg(&services),
    )?;
    service_is("")?;
    wrote(&services.join("bach-lock"), LOCK_SERVICE, 0o644)?;
    let ((greeter, greets), (person, uses)) = (GREETER, PERSON);
    let users = format!(
        "{greeter}:x:{greets}:{greets}::{STATE}:/usr/sbin/nologin\n{person}:x:{uses}:{uses}::{HOME}:{PROGRAMS}/{}\n",
        STAYS.0
    );
    let groups =
        format!("{greeter}:x:{greets}:\n{person}:x:{uses}:\n{SEATS}:x:61989:{greeter},{person}\n");
    let secrets = format!("{greeter}:!:20000:0:99999:7:::\n{person}{}\n", secret(""));
    for (name, more, mode) in [
        ("passwd", users, 0o644),
        ("group", groups, 0o644),
        ("shadow", secrets, 0o600),
    ] {
        let theirs = Path::new("/etc").join(name);
        let known = fs::read_to_string(&theirs)
            .map_err(|e| format!("cannot read {}: {e}", theirs.display()))?;
        let new = |line: &&str| !more.lines().any(|one| same_name(one, line));
        let known: String = known
            .lines()
            .filter(new)
            .map(|line| format!("{line}\n"))
            .collect();
        let ours = Path::new(ACCOUNTS).join(name);
        wrote(&ours, &format!("{known}{more}"), mode)?;
        quiet(Command::new("mount").arg("--bind").args([&ours, &theirs]))?;
    }
    quiet(
        Command::new("mount")
            .arg("--bind")
            .arg(&services)
            .arg("/etc/pam.d"),
    )
}

fn secret(ends_on: &str) -> String {
    format!(":{HASH}:20000:0:99999:7::{ends_on}:")
}

fn account_ends_on(before: &str, day: &str) -> Result<(), String> {
    let ours = Path::new(ACCOUNTS).join("shadow");
    let known = fs::read_to_string(&ours).map_err(|e| format!("cannot read the accounts: {e}"))?;
    wrote(&ours, &known.replace(&secret(before), &secret(day)), 0o600)
}

fn tries_a_password_beforehand() -> Result<(), String> {
    let guard = Path::new(PROGRAMS).join(GUARD[0]);
    let tried = |answer: &str, wanted: i32, says: &str| {
        let (code, said) = answered(&guard, PERSON.0, answer)?;
        if code != Some(wanted) || !said.contains(says) || said.contains(answer) {
            return Err(format!(
                "a login was tried beforehand and ended with {code:?} and not {wanted}: {said:?}"
            ));
        }
        Ok(())
    };
    tried(NOT_IT, 1, "That was not right")?;
    tried(PASSWORD, 0, "")?;
    account_ends_on("", LONG_AGO)?;
    tried(PASSWORD, 1, "may not log in here")?;
    account_ends_on(LONG_AGO, "")?;
    tried(PASSWORD, 0, "")?;
    say(
        "vm-guest: a password was tried before anything was switched, and an account that has ended was no yes",
    );
    Ok(())
}

fn same_name(one: &str, other: &str) -> bool {
    one.split(':').next() == other.split(':').next()
}

fn boot_is_over() -> Result<(), String> {
    match fs::remove_file(NO_LOGIN) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("cannot remove {NO_LOGIN}: {e}"))
        }
        _ => Ok(()),
    }
}

fn laid_out(bach: &Path) -> Result<PathBuf, String> {
    boot_is_over()?;
    accounts()?;
    let core = in_a_folder_of_its_own(bach, PROGRAMS, &BESIDE)?;
    let this = std::env::current_exe().map_err(|e| format!("cannot find xtask: {e}"))?;
    let [second, ..] = SECOND;
    fs::copy(&this, Path::new(PROGRAMS).join(second))
        .map_err(|e| format!("cannot copy {}: {e}", this.display()))?;
    for (name, text) in [SCRIPT, STAYS, LOCKS] {
        wrote(&Path::new(PROGRAMS).join(name), text, 0o755)?;
    }
    for path in [SESSIONS, LOCAL_SESSIONS, SETTINGS, STATE, LOOKS] {
        folder(path)?;
        mount("tmpfs", path)?;
        fs::set_permissions(path, Permissions::from_mode(0o755))
            .map_err(|e| format!("cannot open {path} for others: {e}"))?;
    }
    wrote(
        &Path::new(SETTINGS).join("login.kdl"),
        "version 1\nmain-screen \"port:Virtual-3\"\n",
        0o644,
    )?;
    owned(Path::new(STATE), GREETER, 0o700)?;
    fs::set_permissions(LOOKS, Permissions::from_mode(0o1733))
        .map_err(|e| format!("cannot open {LOOKS} for others: {e}"))?;
    session_is(STAYS)?;
    for path in [
        HOME.to_string(),
        format!("{HOME}/run"),
        format!("{HOME}/.config/bach"),
    ] {
        folder(&path)?;
    }
    wrote(
        &Path::new(HOME).join(".config/bach/config.kdl"),
        &format!("{}{MONITORS}", settings_of("    show-on-login yes\n")),
        0o644,
    )?;
    wrote(
        &Path::new(HOME).join(".config/bach/lock.kdl"),
        "version 1\nbackground \"~/wallpaper.jpg\"\n",
        0o644,
    )?;
    fs::write(Path::new(HOME).join("wallpaper.jpg"), PICTURE)
        .map_err(|e| format!("cannot write a wallpaper: {e}"))?;
    for path in ["", "run", ".config", ".config/bach"] {
        owned(&Path::new(HOME).join(path), PERSON, 0o700)?;
    }
    owned(
        &Path::new(HOME).join(".config/bach/config.kdl"),
        PERSON,
        0o600,
    )?;
    Ok(core)
}

struct Drawn {
    core: u32,
    guard: u32,
    program: u32,
}

struct Stand {
    greetd: Child,
    keyboard: Keyboard,
    seatd: u32,
}

fn recorded(folder: &Path) -> String {
    fs::read(folder.join(BOX))
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

pub fn spent(stat: &str) -> Option<u64> {
    let (_, told) = stat.rsplit_once(')')?;
    let mut times = told.split_whitespace().skip(11);
    let [used, asked] = [times.next()?, times.next()?].map(str::parse::<u64>);
    Some(used.ok()? + asked.ok()?)
}

fn spent_by_the_login() -> Result<Vec<(u32, u64)>, String> {
    let mut all = Vec::new();
    for words in [&GUARD[..], &OWN, &TEXT] {
        for pid in that_run(words)? {
            let stat = fs::read_to_string(format!("/proc/{pid}/stat"));
            all.extend(
                stat.ok()
                    .as_deref()
                    .and_then(spent)
                    .map(|spent| (pid, spent)),
            );
        }
    }
    Ok(all)
}

fn rests(when: &str) -> Result<(), String> {
    let mut before = spent_by_the_login()?;
    let started = Instant::now();
    loop {
        sleep(RESTS_FOR);
        let now = spent_by_the_login()?;
        let is_quiet = |(pid, spent): &(u32, u64)| {
            let then = before.iter().find(|(one, _)| one == pid);
            then.is_some_and(|(_, then)| spent.saturating_sub(*then) <= RESTS_WITH)
        };
        if now.iter().all(is_quiet) {
            return Ok(());
        }
        if started.elapsed() > COMES_WITHIN {
            return Err(format!(
                "{when}: the login did not come to rest within {} s: its processes used {before:?} and half a second later {now:?} hundredths of a second",
                COMES_WITHIN.as_secs()
            ));
        }
        before = now;
    }
}

fn only(found: &[u32]) -> Option<u32> {
    match found {
        [one] => Some(*one),
        _ => None,
    }
}

fn on_the_screens(times: usize) -> Result<Option<Drawn>, String> {
    let Some(core) = only(&that_run(&CORE)?) else {
        return Ok(None);
    };
    let Ok(starter) = starter_of(core) else {
        return Ok(None);
    };
    let parts = children(starter)?;
    let part = |words: &[&str]| {
        let parts = parts.iter().copied();
        only(&parts.filter(|pid| is_one(*pid, words)).collect::<Vec<_>>())
    };
    let (Some(guard), Some(program)) = (part(&GUARD), part(&OWN).or(part(&SECOND))) else {
        return Ok(None);
    };
    let recorded = recorded(Path::new(STATE));
    if parts.len() != 2 || recorded.matches(HAS_THE_SCREENS).count() != times {
        return Ok(None);
    }
    let lit = lit(&parse_state(&read_state()?))?.len();
    Ok((lit == 2).then_some(Drawn {
        core,
        guard,
        program,
    }))
}

fn drawn(before: Option<&Drawn>, times: usize, when: &str) -> Result<Drawn, String> {
    let says = || format!("{when}: no login screen with a guard and both screens came");
    let drawn = until(COMES_WITHIN, says, || {
        let drawn = on_the_screens(times)?;
        Ok(drawn.filter(|drawn| before.is_none_or(|before| before.core != drawn.core)))
    })?;
    rests(when)?;
    Ok(drawn)
}

fn has_the_keyboard(pid: u32) -> bool {
    let Ok(handles) = fs::read_dir(format!("/proc/{pid}/fd")) else {
        return false;
    };
    handles
        .filter_map(|handle| fs::read_link(handle.ok()?.path()).ok())
        .filter_map(|to| to.strip_prefix("/dev/input").ok().map(Path::to_path_buf))
        .any(|event| {
            let name = Path::new("/sys/class/input")
                .join(event)
                .join("device/name");
            fs::read_to_string(name).is_ok_and(|name| name.trim() == super::keyboard::NAMED)
        })
}

fn hears_the_keyboard(pid: u32) -> Result<(), String> {
    let says = || format!("process {pid} did not take the test's keyboard");
    until(HEARD_WITHIN, says, || {
        Ok(has_the_keyboard(pid).then_some(()))
    })?;
    rests("the test's keyboard was plugged in")
}

pub fn listening(table: &str, counts: impl Fn(u64, &str) -> bool) -> Vec<String> {
    let listens = |line: &str| {
        let mut words = line.split_whitespace().skip(3);
        let flags = u32::from_str_radix(words.next()?, 16).ok()?;
        let handle: u64 = words.nth(2)?.parse().ok()?;
        let name = words
            .next()
            .unwrap_or("a socket without a name")
            .to_string();
        (flags & LISTENS != 0 && counts(handle, &name)).then_some(name)
    };
    table.lines().skip(1).filter_map(listens).collect()
}

fn takes_nobody(drawn: &Drawn) -> Result<(), String> {
    let mut handles = Vec::new();
    for pid in [
        drawn.core,
        starter_of(drawn.core)?,
        drawn.guard,
        drawn.program,
    ] {
        let folder = format!("/proc/{pid}/fd");
        let entries = fs::read_dir(&folder).map_err(|e| format!("cannot list {folder}: {e}"))?;
        handles.extend(entries.filter_map(|entry| {
            let to = fs::read_link(entry.ok()?.path()).ok()?;
            let number = to.to_str()?.strip_prefix("socket:[")?.strip_suffix(']')?;
            number.parse::<u64>().ok()
        }));
    }
    let table = fs::read_to_string("/proc/net/unix")
        .map_err(|e| format!("cannot read the list of sockets: {e}"))?;
    match listening(&table, |handle, _| handles.contains(&handle)).as_slice() {
        [] if !handles.is_empty() => Ok(()),
        found => Err(format!(
            "the login screen should have sockets and listen on none of them: it has {} and listens on {found:?}",
            handles.len()
        )),
    }
}

fn keeps_keys_to_itself(drawn: &Drawn) -> Result<(), String> {
    let is_told = |pid: u32| {
        let told = read(Path::new(&format!("/proc/{pid}/environ")))?;
        Ok::<bool, String>(told.split('\0').any(|one| one == KEY_LOG))
    };
    let script = that_run(&["sh", &format!("{PROGRAMS}/{}", SCRIPT.0)])?;
    match only(&script) {
        Some(script) if is_told(script)? => {}
        _ => return Err(format!("{script:?} was not started with {KEY_LOG}")),
    }
    for pid in [
        drawn.core,
        starter_of(drawn.core)?,
        drawn.guard,
        drawn.program,
    ] {
        if is_told(pid)? {
            return Err(format!("the login writes each key into a log: {pid}"));
        }
    }
    let memory = format!("/proc/{}/environ", drawn.core);
    let about = fs::metadata(&memory).map_err(|e| format!("cannot look at {memory}: {e}"))?;
    if about.uid() != 0 {
        return Err("a crash of the login would leave a memory file".to_string());
    }
    match loud_settings(TERMINAL)?.as_slice() {
        [] => Ok(()),
        loud => Err(format!(
            "the text console beneath the login still has {loud:?} on"
        )),
    }
}

fn says_who_runs_it(greetd: u32) -> Result<(), String> {
    let says = read(&Path::new(STATE).join("greetd"))?;
    let boot = read(Path::new("/proc/sys/kernel/random/boot_id"))?;
    let stat = read(Path::new(&format!("/proc/{greetd}/stat")))?;
    let began = stat
        .rsplit_once(')')
        .and_then(|(_, told)| told.split_whitespace().nth(19))
        .ok_or("/proc does not say when greetd started")?;
    let wanted = format!("{} {greetd} {began} gui\n", boot.trim());
    (says == wanted).then_some(()).ok_or_else(|| {
        format!("the login says {says:?} of the greetd that runs it, not {wanted:?}")
    })
}

pub fn main_place(recorded: &str) -> Option<&str> {
    let last = recorded
        .lines()
        .rev()
        .filter_map(super::recorded)
        .find(|line| line.ends_with(MAIN))?;
    last.strip_suffix(MAIN)?.rsplit(' ').next()
}

fn begins_on_the_named_screen() -> Result<(), String> {
    let recorded = recorded(Path::new(STATE));
    let place = main_place(&recorded);
    (place == Some("2")).then_some(()).ok_or_else(|| {
        format!(
            "login.kdl names the screen of place 2, and the main one is that of place {place:?}"
        )
    })
}

pub fn at_the_cursor(screen: &[u8]) -> Option<String> {
    let (head, cells) = screen.split_at_checked(4)?;
    let [_, columns, x, y] = head else {
        return None;
    };
    let row = cells
        .chunks_exact(2)
        .skip(usize::from(*y) * usize::from(*columns));
    let line = row.take(usize::from(*x)).filter_map(|cell| cell.first());
    Some(line.map(|letter| char::from(*letter)).collect())
}

fn console() -> Result<Vec<u8>, String> {
    fs::read(CONSOLE).map_err(|e| format!("cannot read {CONSOLE}: {e}"))
}

fn letters(screen: &[u8]) -> String {
    let cells = screen.get(4..).unwrap_or_default().chunks_exact(2);
    let letters = cells.filter_map(|cell| cell.first());
    letters.map(|letter| char::from(*letter)).collect()
}

fn prompts(wanted: &str, within: Duration, when: &str) -> Result<(), String> {
    let says = || {
        let line = console().ok().and_then(|screen| at_the_cursor(&screen));
        format!("{when}: the console does not ask {wanted:?} but says {line:?}")
    };
    until(within, says, || {
        let line = at_the_cursor(&console()?).unwrap_or_default();
        Ok((line.trim_end() == wanted).then_some(()))
    })
}

fn told_of_a_sleep(said: &str) -> Option<u64> {
    let slept = said.lines().find_map(|line| line.strip_prefix(SLEPT));
    slept.and_then(|milliseconds| milliseconds.parse().ok())
}

impl Stand {
    fn is_there(&mut self, when: &str) -> Result<(), String> {
        match self.greetd.try_wait() {
            Ok(None) => Ok(()),
            Ok(Some(how)) => Err(format!("{when}: greetd ended ({how})")),
            Err(error) => Err(format!("cannot ask for the end of greetd: {error}")),
        }
    }

    fn logins(&self, wanted: usize, when: &str) -> Result<(), String> {
        let greetd = self.greetd.id();
        let says = || {
            let found = children(greetd).map_or(0, |found| found.len());
            format!("{when}: greetd has {found} sessions and not {wanted}")
        };
        until(HEARD_WITHIN, says, || {
            Ok((children(greetd)?.len() == wanted).then_some(()))
        })?;
        rests(when)?;
        match children(greetd)?.len() {
            found if found == wanted => Ok(()),
            _ => Err(says()),
        }
    }

    fn types(&mut self, word: &str) -> Result<(), String> {
        types(&mut self.keyboard, word)
    }

    fn begins_a_shell(&mut self, when: &str) -> Result<(), String> {
        let said = self.begins_with(&["XDG_SESSION_TYPE=tty"], when)?;
        let is_for_a_desktop = |line: &&str| line.starts_with(DESKTOP) || line.starts_with(SLEPT);
        match said.lines().find(is_for_a_desktop) {
            Some(line) => Err(format!("{when}: the shell was told {line:?}")),
            None => Ok(()),
        }
    }

    fn begins(&mut self, how: &str, session: &str, when: &str) -> Result<(), String> {
        let kind = format!("XDG_SESSION_TYPE={how}");
        let desktop = format!("{DESKTOP}{session}");
        let said = self.begins_with(&[&kind, &desktop], when)?;
        match told_of_a_sleep(&said) {
            Some(_) => Ok(()),
            None => Err(format!(
                "{when}: the session is not told how long the machine has slept"
            )),
        }
    }

    fn begins_with(&mut self, told: &[&str], when: &str) -> Result<String, String> {
        let began = Path::new(HOME).join("began");
        let says = || format!("{when}: no session began");
        until(COMES_WITHIN, says, || Ok(began.exists().then_some(())))?;
        self.is_there(when)?;
        let said = fs::read_to_string(Path::new(HOME).join("said"))
            .map_err(|e| format!("cannot read what the session said: {e}"))?;
        for wanted in [PERSON.0, TERMINAL].iter().chain(told) {
            if !said.lines().any(|line| line == *wanted) {
                return Err(format!(
                    "{when}: the session does not say {wanted:?} but {said:?}"
                ));
            }
        }
        if said.contains("GREETD_SOCK=") {
            return Err(format!("{when}: the session was told where greetd listens"));
        }
        let mut left = that_run(&CORE)?;
        left.extend(that_run(&GUARD)?);
        left.extend(that_run(&OWN)?);
        left.extend(that_run(&SECOND)?);
        if !left.is_empty() {
            return Err(format!("{when}: the login still runs as {left:?}"));
        }
        Ok(said)
    }

    fn is_over(&self) -> Result<(), String> {
        let ends = Path::new(HOME).join("ends");
        fs::write(&ends, "").map_err(|e| format!("cannot end the session: {e}"))
    }

    fn ends(&mut self, when: &str) -> Result<Drawn, String> {
        self.is_over()?;
        let drawn = drawn(None, 1, when)?;
        hears_the_keyboard(drawn.core)?;
        self.is_there(when)?;
        Ok(drawn)
    }

    fn logs_in_as_text(&mut self, when: &str) -> Result<(), String> {
        self.chooses_as_text(when)?;
        self.begins("wayland", "trial", when)?;
        kept_nowhere(&[PASSWORD], when)
    }

    fn chooses_as_text(&mut self, when: &str) -> Result<(), String> {
        let not_drawn = that_run(&CORE)?;
        if !not_drawn.is_empty() {
            return Err(format!("{when}: the drawn login runs beside it"));
        }
        self.types(PERSON.0)?;
        prompts("Password:", HEARD_WITHIN, when)?;
        self.types(PASSWORD)?;
        prompts("Number:", HEARD_WITHIN, when)?;
        if letters(&console()?).contains(PASSWORD) {
            return Err(format!("{when}: the console shows the password"));
        }
        self.types("1")
    }
}

fn kept_nowhere(words: &[&str], when: &str) -> Result<(), String> {
    let mut texts = vec![
        ("greetd's output".to_string(), read(Path::new(GREETD))?),
        ("the console".to_string(), letters(&console()?)),
        ("the kernel's log".to_string(), kernel_log()?.join("\n")),
    ];
    let mut folders = vec![PathBuf::from(STATE)];
    while let Some(folder) = folders.pop() {
        let entries =
            fs::read_dir(&folder).map_err(|e| format!("cannot list {}: {e}", folder.display()))?;
        for path in entries.filter_map(|entry| Some(entry.ok()?.path())) {
            if path.is_dir() {
                folders.push(path);
            } else {
                texts.push((path.display().to_string(), read(&path)?));
            }
        }
    }
    if texts.len() < 5 {
        return Err(format!("{when}: the login kept no files to look at"));
    }
    for (place, text) in texts {
        if words.iter().any(|word| text.contains(word)) {
            return Err(format!("{when}: {place} holds a typed password"));
        }
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, String> {
    fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn refused_before(wanted: bool) -> Result<bool, String> {
    let tally = Path::new(FAILURES).join(PERSON.0);
    match fs::metadata(&tally) {
        Ok(about) => Ok((about.len() > 0) == wanted),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(!wanted),
        Err(e) => Err(format!("cannot look at {}: {e}", tally.display())),
    }
}

fn counts_nothing(when: &str) -> Result<(), String> {
    match refused_before(false)? {
        true => Ok(()),
        false => Err(format!("{when}, and that is counted as a wrong password")),
    }
}

fn lets_in_only_the_right_password(stand: &mut Stand) -> Result<Drawn, String> {
    let first = drawn(None, 1, "greetd started")?;
    hears_the_keyboard(first.core)?;
    takes_nobody(&first)?;
    keeps_keys_to_itself(&first)?;
    says_who_runs_it(stand.greetd.id())?;
    begins_on_the_named_screen()?;
    two_cards::comes_to_the_login()?;
    let when = "a password was typed as the name";
    stand.logins(1, when)?;
    stand.types(PASSWORD)?;
    stand.logins(2, when)?;
    stand.types(NOT_IT)?;
    stand.logins(1, when)?;
    stand.keyboard.press(&[ESCAPE])?;
    let when = "a login was given up at its password";
    stand.types(PERSON.0)?;
    stand.logins(2, when)?;
    stand.keyboard.press(&[ESCAPE])?;
    stand.logins(1, when)?;
    counts_nothing(when)?;
    let when = "a wrong password was typed";
    stand.types(PERSON.0)?;
    stand.logins(2, when)?;
    stand.types(NOT_IT)?;
    stand.logins(1, when)?;
    if !refused_before(true)? {
        return Err(format!("{when}, and no failed login is counted"));
    }
    kept_nowhere(&[PASSWORD, NOT_IT], when)?;
    let when = "the right password was typed after a wrong one";
    stand.types(PASSWORD)?;
    stand.begins("wayland", "trial", when)?;
    two_cards::goes_with_the_login()?;
    kept_nowhere(&[PASSWORD, NOT_IT], when)?;
    let last = read(&Path::new(STATE).join("last"))?;
    let wanted = format!("name {}\nuser {}\nsession trial\n", PERSON.0, PERSON.1);
    if last != wanted {
        return Err(format!("{when}: the login keeps {last:?} of the last one"));
    }
    say(
        "vm-guest: the login took no connection, said which greetd runs it, counted no login that was given up, refused a wrong name and a wrong password, kept neither, and let the right one in",
    );
    stand.ends("the first session ended")
}

fn crashes_halfway(stand: &mut Stand, first: &Drawn) -> Result<(), String> {
    let when = "the login program was killed while the password was asked for";
    stand.keyboard.press(&[LETTER])?;
    stand.logins(2, when)?;
    send(first.program, "KILL")?;
    let second = drawn(None, 2, when)?;
    if second.guard != first.guard {
        return Err(format!("{when}: its guard went as well"));
    }
    stand.logins(1, when)?;
    counts_nothing(when)?;
    let when = "the guard was killed while the password was asked for";
    stand.keyboard.press(&[LETTER])?;
    stand.logins(2, when)?;
    send(second.guard, "KILL")?;
    let third = drawn(None, 3, when)?;
    if [third.core, second.core] != [first.core; 2] {
        return Err(format!("{when}: Bach itself was started again"));
    }
    stand.logins(1, when)?;
    counts_nothing(when)?;
    stand.types(PASSWORD)?;
    let when = "the password was typed after both had been killed";
    stand.begins("wayland", "trial", when)?;
    say(
        "vm-guest: the login came back after its program and its guard were killed halfway, and let somebody in",
    );
    Ok(())
}

fn a_locked_session_dies(stand: &mut Stand) -> Result<Drawn, String> {
    session_is(LOCKS)?;
    stand.types(PASSWORD)?;
    let when = "the session was Bach";
    let says = || format!("{when}: it did not start");
    let bach = until(COMES_WITHIN, says, || Ok(only(&that_run(&LOCKED)?)))?;
    hears_the_keyboard(bach)?;
    let state = Path::new(HOME).join(".local/state");
    let own = Path::new(SETTINGS).join("login.kdl");
    fs::remove_file(&own).map_err(|e| format!("cannot remove {}: {e}", own.display()))?;
    let picture = Path::new(LOOKS).join(PERSON.1.to_string());
    let monitors = picture.with_extension("monitors");
    let says = || format!("{when}: it left no picture and no monitors for the login screen");
    until(COMES_WITHIN, says, || {
        let is_whole = |left: fs::Metadata| {
            left.is_file() && (left.uid(), left.len()) == (PERSON.1, PICTURE_BYTES)
        };
        let has_left = fs::symlink_metadata(&picture).is_ok_and(is_whole) && monitors.is_file();
        Ok(has_left.then_some(()))
    })?;
    stand.keyboard.press(&LOCK_KEY)?;
    let says = || format!("{when}: the lock key did not lock it");
    until(HEARD_WITHIN, says, || {
        Ok(recorded(&state).contains(HAS_THE_LOCK).then_some(()))
    })?;
    send(bach, "KILL")?;
    let when = "the locked session was killed";
    let drawn = drawn(None, 1, when)?;
    hears_the_keyboard(drawn.core)?;
    let says = || format!("{when}: the login screen does not show the person's picture");
    until(HEARD_WITHIN, says, || {
        let recorded = recorded(Path::new(STATE));
        Ok(recorded.contains(SHOWS_THE_PICTURE).then_some(()))
    })?;
    let says = || format!("{when}: the login screen does not place the monitors as the person did");
    until(HEARD_WITHIN, says, || {
        let recorded = recorded(Path::new(STATE));
        let stands = recorded.contains(SCALED) && main_place(&recorded) == Some("2");
        Ok(stands.then_some(()))
    })?;
    nothing_is_left(Some(PERSON.1), when)?;
    stand.is_there(when)?;
    session_is(STAYS)?;
    say(
        "vm-guest: a locked session that was killed left the login screen, with the person's wallpaper and monitors, and nothing else",
    );
    Ok(drawn)
}

fn waits_beneath() -> Result<u64, String> {
    let without_waiting = File::options()
        .read(true)
        .custom_flags(NOT_ITS_OWN)
        .open(TERMINAL);
    let console = without_waiting.map_err(|e| format!("cannot open {TERMINAL}: {e}"))?;
    ioctl_fionread(&console).map_err(|e| format!("cannot ask what waits on {TERMINAL}: {e}"))
}

fn dies_with_keys_beneath(stand: &mut Stand, core: u32) -> Result<(), String> {
    let when = "the login screen ran, and keys came to the console beneath it";
    stand.logins(1, when)?;
    quiet(Command::new("stty").args(["-F", TERMINAL, "-icanon"]))?;
    stand.keyboard.press(&GIVES_THE_KEYS_BACK)?;
    presses(&mut stand.keyboard, NOT_IT)?;
    stand.keyboard.has_pressed()?;
    stand.logins(2, when)?;
    is_forgotten_beneath(when)?;
    freeze(core)?;
    presses(&mut stand.keyboard, NOT_IT)?;
    let says = || "Alt+SysRq+R did not give the keys to the console beneath the login".to_string();
    until(HEARD_WITHIN, says, || {
        Ok((waits_beneath()? >= NOT_IT.len() as u64).then_some(()))
    })?;
    send(core, "KILL")
}

fn is_forgotten_beneath(when: &str) -> Result<(), String> {
    match waits_beneath()? {
        0 if !letters(&console()?).contains(NOT_IT) => Ok(()),
        0 => Err(format!("{when}: the console shows what was typed before")),
        _ => Err(format!(
            "{when}: what was typed before waits on the console"
        )),
    }
}

fn fails_three_times(stand: &mut Stand, mut last: Drawn) -> Result<Drawn, String> {
    for times in 1..3 {
        dies_with_keys_beneath(stand, last.core)?;
        let when = format!("the login was killed {times} times");
        last = drawn(Some(&last), 1, &when)?;
        is_forgotten_beneath(&when)?;
        hears_the_keyboard(last.core)?;
    }
    dies_with_keys_beneath(stand, last.core)?;
    let when = "the login was killed three times";
    prompts("Name:", COMES_WITHIN, when)?;
    is_forgotten_beneath(when)?;
    stand.logs_in_as_text(when)?;
    say(
        "vm-guest: what was typed at a login screen that died reached no other, and after three deaths the text login let somebody in",
    );
    stand.ends("the session of the text login ended")
}

fn the_key_brings_the_text(stand: &mut Stand) -> Result<Drawn, String> {
    stand.keyboard.press(&EMERGENCY)?;
    let when = "the emergency key was pressed at the login screen";
    prompts("Name:", COMES_WITHIN, when)?;
    let text = that_run(&TEXT)?;
    if text.len() != 1 {
        return Err(format!("{when}: the text login runs as {text:?}"));
    }
    stand.logs_in_as_text(when)?;
    say("vm-guest: the emergency key brought the text login at once");
    stand.ends("the session after the emergency key ended")
}

fn hangs(stand: &mut Stand, first: &Drawn) -> Result<(), String> {
    freeze(stand.seatd)?;
    let begun = Instant::now();
    let other = Keyboard::plugged()?;
    let says = || "the login that stood still did not end".to_string();
    let ended = until(HANGS_AT_MOST, says, || {
        Ok((!is_one(first.core, &CORE)).then(|| begun.elapsed()))
    });
    send(stand.seatd, "CONT")?;
    if ended? < HANGS_AT_LEAST {
        return Err("the login ended before it could have stood still for long".to_string());
    }
    drop(other);
    let when = "a login that stood still had ended";
    let drawn = drawn(Some(first), 1, when)?;
    hears_the_keyboard(drawn.core)?;
    stand.types(PASSWORD)?;
    stand.begins("wayland", "trial", when)?;
    say("vm-guest: a login that stood still ended by itself, and the next one let somebody in");
    Ok(())
}

fn five_failures_bring_the_text(stand: &mut Stand) -> Result<(), String> {
    let settings = Path::new(SETTINGS).join("login.kdl");
    wrote(
        &settings,
        "version 1\nlogin {\n  program \"/bin/false\"\n}\n",
        0o644,
    )?;
    let when = "a login program had ended at once, twice";
    let first = stand.ends(when)?;
    send(first.program, "KILL")?;
    let second = drawn(None, 2, "ours was killed after it")?;
    freeze(second.program)?;
    let third = drawn(None, 3, "ours stood still after it")?;
    if [third.core, second.core] != [first.core; 2] {
        return Err(format!("{when}: Bach itself was started again"));
    }
    send(third.program, "KILL")?;
    let when = "the login programs had failed five times";
    prompts("Name:", COMES_WITHIN, when)?;
    let recorded = recorded(Path::new(STATE));
    if recorded.matches(HAS_THE_SCREENS).count() != 3 || !recorded.contains(GIVES_UP) {
        return Err(format!("{when}: the text login came in another way"));
    }
    fs::remove_file(&settings).map_err(|e| format!("cannot remove the settings: {e}"))?;
    stand.logs_in_as_text(when)?;
    say(
        "vm-guest: a login program that never came up, then ours, killed twice and frozen once, brought the text login without a second run of Bach",
    );
    Ok(())
}

fn without_a_session(stand: &mut Stand) -> Result<(), String> {
    let list = Path::new(SESSIONS).join("trial.desktop");
    fs::remove_file(&list).map_err(|e| format!("cannot remove the session: {e}"))?;
    stand.is_over()?;
    let when = "no session was installed";
    prompts("Name:", COMES_WITHIN, when)?;
    let recorded = recorded(Path::new(STATE));
    if !recorded.contains(NOBODY) || !recorded.contains(GIVES_UP) {
        return Err(format!("{when}: the text login came in another way"));
    }
    stand.chooses_as_text(when)?;
    stand.begins_a_shell(when)?;
    session_is(STAYS)?;
    say(
        "vm-guest: a login screen without a session to start made room for the text login, which let somebody into their own shell",
    );
    Ok(())
}

fn a_second_program_asks_twice(stand: &mut Stand) -> Result<(), String> {
    let [_, _, _, kept] = SECOND;
    let settings = Path::new(SETTINGS).join("login.kdl");
    folder(kept)?;
    owned(Path::new(kept), GREETER, 0o700)?;
    let words = SECOND.map(|word| format!("{word:?}"));
    let [_, ref words @ ..] = words;
    let program = format!("\"{PROGRAMS}/{}\" {}", SECOND[0], words.join(" "));
    wrote(
        &settings,
        &format!("version 1\nlogin {{\n  program {program}\n}}\n"),
        0o644,
    )?;
    service_is(ASKS_AGAIN)?;
    let first = stand.ends("the session before the second login program ended")?;
    let when = "a second login program ran";
    if !is_one(first.program, &SECOND) {
        return Err(format!(
            "{when}: Bach started another one than login.kdl names"
        ));
    }
    let said = Path::new(kept).join(SAID);
    let asked = |times: usize, when: &str| {
        let wanted = format!("{TOLD}ask");
        let says = || format!("{when}: the guard did not ask {times} times");
        until(HEARD_WITHIN, says, || {
            Ok((read(&said)?.matches(&wanted).count() == times).then_some(()))
        })
    };
    asked(1, when)?;
    stand.types(PERSON.0)?;
    asked(2, when)?;
    stand.types(NOT_IT)?;
    let when = "a second login program sent a wrong password";
    asked(3, when)?;
    stand.logins(1, when)?;
    stand.types("")?;
    asked(4, when)?;
    let when = "the system asked a second question";
    stand.types(PASSWORD)?;
    asked(5, when)?;
    stand.keyboard.press(&[ESCAPE])?;
    asked(6, when)?;
    stand.logins(1, when)?;
    if !is_one(first.program, &SECOND) || !is_one(first.guard, &GUARD) {
        return Err(format!(
            "{when}: giving it up ended the login program or its guard"
        ));
    }
    stand.types("")?;
    asked(7, when)?;
    stand.types(PASSWORD)?;
    asked(8, when)?;
    stand.types(CODE)?;
    stand.begins("wayland", "trial", when)?;
    let answers = read(&said)?.matches(&format!("{SENT}answer")).count();
    if answers != 4 {
        return Err(format!("{when}: {answers} answers were sent and not 4"));
    }
    kept_nowhere(&[PASSWORD, NOT_IT, CODE], when)?;
    fs::remove_file(&settings).map_err(|e| format!("cannot remove the settings: {e}"))?;
    service_is("")?;
    say(
        "vm-guest: a login program that is not ours was refused a wrong password, answered two questions, gave one up, and let somebody in",
    );
    Ok(())
}

fn lives(stand: &mut Stand) -> Result<(), String> {
    let first = lets_in_only_the_right_password(stand)?;
    crashes_halfway(stand, &first)?;
    stand.ends("the session after the crashes ended")?;
    let next = a_locked_session_dies(stand)?;
    fails_three_times(stand, next)?;
    let next = the_key_brings_the_text(stand)?;
    hangs(stand, &next)?;
    five_failures_bring_the_text(stand)?;
    without_a_session(stand)?;
    a_second_program_asks_twice(stand)?;
    stand.ends("the last session ended")?;
    stand.is_there("everything was tried")
}

fn greetds_settings(of: &str, console: &str, more: &str) -> Result<String, String> {
    let settings = format!("{of}.toml");
    let greeter = GREETER.0;
    let text = format!(
        "[terminal]\nvt = {console}\n[general]\nservice = \"bach-login\"\nsource_profile = false\nrunfile = \"{of}.run\"\n[default_session]\ncommand = \"env {KEY_LOG} {PROGRAMS}/{}{more}\"\nuser = \"{greeter}\"\nservice = \"bach-login\"\n",
        SCRIPT.0
    );
    wrote(Path::new(&settings), &text, 0o600)?;
    Ok(settings)
}

fn started(bach: &Path) -> Result<Child, String> {
    let settings = greetds_settings(GREETD, "1", "")?;
    let out = File::create(GREETD).map_err(|e| format!("cannot open {GREETD}: {e}"))?;
    let err = out
        .try_clone()
        .map_err(|e| format!("cannot open {GREETD} twice: {e}"))?;
    let program = bach.with_file_name(greetd::PROGRAM);
    Command::new(&program)
        .args(["--config", &settings])
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", program.display()))
}

fn ends_with_greetd(mut greetd: Child) -> Result<(), String> {
    send(greetd.id(), "TERM")?;
    let says = || "greetd did not end when it was told to".to_string();
    let ended = until(HEARD_WITHIN, says, || {
        greetd
            .try_wait()
            .map_err(|e| format!("greetd is gone: {e}"))
    });
    if ended.is_err() {
        stop(greetd);
    }
    ended.map(drop)
}

fn say_what_the_login_did() {
    let recorded = recorded(Path::new(STATE));
    let printed = read(Path::new(GREETD)).unwrap_or_default();
    for (whose, text) in [("login's black box", &recorded), ("greetd", &printed)] {
        for line in last_lines(text.lines()) {
            say(&format!("{whose}| {line}"));
        }
    }
    let screen = console().unwrap_or_default();
    let columns = screen.get(1).copied().map_or(80, usize::from).max(1);
    let letters: Vec<char> = letters(&screen).chars().collect();
    for line in letters.chunks(columns) {
        let line: String = line.iter().collect();
        if !line.trim().is_empty() {
            say(&format!("the console| {}", line.trim_end()));
        }
    }
}

pub fn login(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, false), (1, true), (2, true)])?;
    laid_out(bach)?;
    tries_a_password_beforehand()?;
    let seatd = seat(Path::new("seatd"), SEATS)?;
    let greetd = started(bach)?;
    let mut stand = Stand {
        greetd,
        keyboard: Keyboard::plugged()?,
        seatd: seatd.id(),
    };
    let lived = lives(&mut stand);
    if lived.is_err() {
        say_what_the_login_did();
    }
    let ended = ends_with_greetd(stand.greetd);
    let mut problems: Vec<String> = [lived, ended].into_iter().filter_map(Result::err).collect();
    if problems.is_empty() {
        problems.extend(nothing_is_left(None, "greetd ended").err());
        problems.extend(left_behind());
    }
    stop(seatd);
    Ok(problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_known_by_its_name_and_all_its_words() {
        let line = "/run/bach-vm-login/bach\0--login\0";
        assert!(runs_as(line, &CORE));
        assert!(runs_as("bach-guard\0--login\0--text\0", &TEXT));
        for other in ["bach\0--login\0--more\0", "bach\0", "", "core\0--login\0"] {
            assert!(!runs_as(other, &CORE), "{other:?}");
        }
        assert!(!runs_as("bach-guard\0--login\0--text\0", &GUARD));
    }

    #[test]
    fn every_program_of_ours_counts_as_left_however_it_was_started() {
        for line in [
            "/bin/sh\0/run/bach-vm-login/bach-login-start\0--text\0",
            "/run/bach-vm-login/bach\0--starter\0",
            "bach-guard\0--lock\0",
            "bach-lock\0",
        ] {
            assert!(is_ours(line), "{line:?}");
        }
        for line in [
            "xtask\0vm-guest\0/there/bach\0--login\0",
            "bach-vm-greetd\0",
            "",
            "sh\0-c\0bach\0",
        ] {
            assert!(!is_ours(line), "{line:?}");
        }
    }

    #[test]
    fn what_a_process_used_is_read_behind_its_name() {
        let stat = "7 (a (b) 1 2 3) S 1 7 7 0 -1 4 5 0 0 0 31 11 0 0 20 0 1 0 9 8";
        assert_eq!(spent(stat), Some(42));
        assert_eq!(spent("7 (short) S 1 7"), None);
        assert_eq!(spent("nothing"), None);
    }

    #[test]
    fn a_socket_counts_when_it_listens_and_belongs_to_the_login() {
        let table = "Num       RefCount Protocol Flags    Type St Inode Path\n\
            0000000000000000: 00000002 00000000 00010000 0001 01 11 /run/wayland-0\n\
            0000000000000000: 00000003 00000000 00000000 0001 03 12 /run/seatd.sock\n\
            0000000000000000: 00000002 00000000 00010000 0001 01 13 @/tmp/.X11-unix/X0\n\
            0000000000000000: 00000002 00000000 00010000 0001 01 14\n";
        assert_eq!(
            listening(table, |handle, _| [11, 12].contains(&handle)),
            ["/run/wayland-0"]
        );
        assert_eq!(
            listening(table, |handle, _| [13, 14].contains(&handle)),
            ["@/tmp/.X11-unix/X0", "a socket without a name"]
        );
        assert_eq!(
            listening(table, |handle, _| [12].contains(&handle)),
            [""; 0]
        );
    }

    #[test]
    fn the_last_main_screen_in_the_black_box_counts() {
        let one = "12 40 main place 1 is the main screen #0123abcd\n";
        let two =
            "19 42 main place 2 is the main screen #89ab4567\n20 43 look place 1 dark #00000000\n";
        assert_eq!(main_place(&format!("{one}{two}")), Some("2"));
        assert_eq!(main_place(one), Some("1"));
        assert_eq!(
            main_place("12 40 main there is no main screen #0123abcd\n"),
            None
        );
    }

    #[test]
    fn the_line_at_the_cursor_ends_where_the_cursor_stands() {
        let mut screen = vec![2, 6, 5, 1];
        for letter in "old   Name: ".bytes() {
            screen.extend([letter, 7]);
        }
        assert_eq!(at_the_cursor(&screen).as_deref(), Some("Name:"));
        assert_eq!(letters(&screen), "old   Name: ");
        assert_eq!(at_the_cursor(&[2, 6]), None);
        assert_eq!(at_the_cursor(&[2, 6, 5, 9]).as_deref(), Some(""));
    }

    #[test]
    fn an_account_takes_the_place_of_one_with_the_same_name() {
        assert!(same_name("kim:x:1000", "kim:x:1001:1001::/:/bin/sh"));
        assert!(!same_name("kim:x:1000", "kimono:x:1000"));
    }
}

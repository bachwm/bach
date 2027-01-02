use std::fs::{self, File};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::keyboard::{Keyboard, NAMED};
use super::lock_screen::in_a_folder_of_its_own;
use super::locked::{
    EMERGENCY, FOLDER, HELD, READY, another_is_refused, gone, held, held_within, lines_of,
    lock_line, lock_lines, locks, misrecorded, never_two_at_once, opened, read_anew, said,
    settings_with, still_held, unlocks,
};
use super::managed::{children, starter_of};
use super::{
    App, BLACK_BOX, Ending, NO_BUS, POLL, WITHOUT_WAITING, bachctl_within, ended, forget_layouts,
    freeze, lock_shown, plug, quiet, say, send, session, status, window_drawn, write_settings,
};
use crate::{guarded, locker};

const RUN: u64 = 190;
const RESTARTS: usize = 3;
const TERMINAL: [&str; 2] = ["sleep", "7200"];
const TERMINALS: usize = 48;
const PRESSES: usize = 72;
const PRESSED_AT_ONCE: usize = 8;
const FULL: &str = "64 programs are already running from the starter";
const NOT_OPENED: &str = "the emergency terminal could not start";
const PROGRAMS: &str = "/run/bach-vm-without-our-lock";
const SERVICE: &str = include_str!("../../../share/pam.d/bach-lock");
const SERVICES: &str = "/run/bach-vm-pam.d";
const SHADOW: &str = "/run/bach-vm-shadow";
pub const PASSWORD: &str = "zaunkoenig";
pub const HASH: &str = "$6$bachvmtest$q1CStMoxWJ3jUskQsDxL18jHbV2mwNrXlZk7gJV/hl9.ogm3FExRodGY1qlnjBl2aID6a4lMzVfuIJaoHa4o71";
pub const NOT_IT: &str = "qwertz";
pub const ENTER: &str = "28";
const GUARD: [&str; 2] = ["bach-guard", "--lock"];
const LOOK: [&str; 2] = ["bach-guard", "--look"];
const CHECKER: [&str; 3] = ["bach-guard", "--check", "bach-lock"];
const GATE: &str = "/run/bach-vm-gate";
const NOBODY_READS: i32 = 6;
const ASKS: &str = "ask";
const CHECKS: &str = "checking";
const ONE_WRONG: &str = "wrong 1";
const TWO_WRONG: &str = "wrong 2";
const HEARD_WITHIN: Duration = Duration::from_secs(12);
const SILENCE_NOTICED: Duration = Duration::from_secs(30);
const TROUBLE: &str = "the picture is missing";
const OURS_IS_MISSING: &str = "because it could not start: `bach-lock` beside bach could not be used when Bach started: No such file or directory (os error 2)";
const OTHER_CONTRACT: &str = "guarded 2";
const MISFITS: &str = "would fail, because it speaks `guarded 2`, and Bach speaks `guarded 1`";
const OF_THE_GUARD: &str = "Bach's password guard ";
const CANNOT_CHECK: &str =
    "Bach's password guard cannot check a password: there is no service file 'bach-lock' for PAM";
const CHECKED_WITHIN: Duration = Duration::from_secs(60);
pub const ONE_PROBLEM: &str = "Do not rely on the lock before the problem above is repaired.";
const MORE_PROBLEMS: &str = "Do not rely on the lock before the problems above are repaired.";
const NO_LOGIND: &str = "Bach cannot make a sleep wait until the session is locked";
const KEYS_ARE_READ: &str = "every program you run can read what is typed on ";
const NO_SYSTEMD: &str =
    "whether a text console or the login screen lets somebody in without a password: ";
const RELY: &str = "Nothing speaks against the next lock";
const NOT_WHILE_LOCKED: &str =
    "It is not known whether the next lock would work: the session is locked";
const RECORDED: [&str; 15] = [
    "`bachctl lock check` asks whether the next lock would work",
    "Bach's password guard can check a password",
    "Bach's password guard would fail at the next lock",
    "asking the lock program to prepare for the next lock",
    "the lock program told a trouble while it prepared",
    "the lock program is ready for the next lock",
    "the lock program would fail at the next lock",
    "the session is locked: `bachctl lock` asked for it",
    "the lock program has the lock",
    "the guard of the lock runs as process ",
    "how the guard of the lock ended: ",
    "the guard of the lock closed its line: the session stays locked",
    "the lock program asked to open the session, which only the guard can do",
    "the lock program was silent for 15 s",
    "the password was right: the guard opened the session",
];

fn written(path: &str, text: &str, mode: u32) -> Result<(), String> {
    fs::write(path, text)
        .and_then(|()| fs::set_permissions(path, fs::Permissions::from_mode(mode)))
        .map_err(|e| format!("cannot write {path}: {e}"))
}

fn checks_with(first: &str) -> Result<(), String> {
    let path = format!("{SERVICES}/bach-lock");
    written(&path, &format!("{first}{SERVICE}"), 0o644)
}

fn checks_nothing() -> Result<(), String> {
    let path = format!("{SERVICES}/bach-lock");
    fs::remove_file(&path).map_err(|e| format!("cannot take {path} away: {e}"))
}

pub fn password_is(hash: &str) -> Result<(), String> {
    written(SHADOW, &format!("root:{hash}:20000:0:99999:7:::\n"), 0o600)
}

pub fn knows_one_password() -> Result<(), String> {
    fs::create_dir_all(SERVICES).map_err(|e| format!("cannot create {SERVICES}: {e}"))?;
    checks_with("")?;
    password_is(HASH)?;
    for (ours, theirs) in [(SERVICES, "/etc/pam.d"), (SHADOW, "/etc/shadow")] {
        quiet(Command::new("mount").args(["--bind", ours, theirs]))?;
    }
    Ok(())
}

pub fn settings(more: &[&str], restarts: usize) -> Result<String, String> {
    let this = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let this = this.display().to_string();
    let mut program = vec![this.as_str(), guarded::COMMAND, locker::IN_A_FOLDER, FOLDER];
    program.extend(more);
    Ok(settings_with(&program, guarded::CONTRACT, restarts))
}

fn prepared(times: usize, when: &str) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let said = said().unwrap_or_default();
        let found = said.lines().filter(|line| *line == guarded::PREPARED);
        let found = found.count();
        if found == times {
            return Ok(());
        }
        if found > times || started.elapsed() > HEARD_WITHIN {
            return Err(format!(
                "{when}: the lock program prepared {found} times and not {times} times"
            ));
        }
        sleep(POLL);
    }
}

pub fn told_of_the_lock(bach: &Path, wanted: &str, when: &str) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let told = status(bach)?;
        if told
            .lines()
            .any(|line| line.starts_with("lock: ") && line.ends_with(wanted))
        {
            return Ok(());
        }
        if started.elapsed() > HEARD_WITHIN {
            return Err(format!(
                "{when}: `bachctl status` does not say {wanted:?} of the lock: {:?}",
                lock_line(&told)
            ));
        }
        sleep(POLL);
    }
}

fn checked_by_hand(bach: &Path) -> Result<String, String> {
    bachctl_within(CHECKED_WITHIN, bach, &["lock", "check"])
}

pub fn finds_a_fault(bach: &Path, wanted: &[&str], when: &str) -> Result<(), String> {
    match checked_by_hand(bach) {
        Ok(text) => Err(format!(
            "{when}: `bachctl lock check` found no fault: {text}"
        )),
        Err(text) if wanted.iter().all(|wanted| text.contains(wanted)) => Ok(()),
        Err(text) => Err(format!("{when}: {text}")),
    }
}

fn checks_the_lock(bach: &Path) -> Result<(), String> {
    checks_nothing()?;
    let when = "the service file of the lock was gone";
    finds_a_fault(bach, &[CANNOT_CHECK, NO_LOGIND, MORE_PROBLEMS], when)?;
    prepared(5, when)?;
    checks_with("")?;
    let when = "the service file of the lock was back";
    let wanted = [NO_LOGIND, KEYS_ARE_READ, NAMED, NO_SYSTEMD, ONE_PROBLEM];
    finds_a_fault(bach, &wanted, when)?;
    prepared(6, when)
}

pub fn found_well(bach: &Path, who: &str, when: &str) -> Result<(), String> {
    let text = checked_by_hand(bach).map_err(|text| format!("{when}: {text}"))?;
    match text.contains(who) && text.contains(RELY) {
        true => Ok(()),
        false => Err(format!(
            "{when}: `bachctl lock check` does not say {who:?} and {RELY:?}: {text}"
        )),
    }
}

fn tells_a_misfit(bach: &Path) -> Result<(), String> {
    checks_nothing()?;
    read_anew(
        bach,
        &settings(&[guarded::SPEAKS, OTHER_CONTRACT], RESTARTS)?,
    )?;
    let when = "the settings name a lock program that speaks another contract";
    told_of_the_lock(bach, MISFITS, when)?;
    told_of_the_lock(bach, CANNOT_CHECK, "the service file of the lock was gone")?;
    checks_with("")?;
    read_anew(bach, &settings(&[], RESTARTS)?)?;
    let when = "the settings name the lock program that fits again";
    prepared(4, when)?;
    opened(bach, READY)?;
    let told = status(bach)?;
    match lock_lines(&told).find(|line| line.contains(OF_THE_GUARD)) {
        Some(line) => Err(format!(
            "{when}, and the service file is back: `bachctl status` still says {line:?}"
        )),
        None => Ok(()),
    }
}

pub fn guard_says(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(guarded::GUARD))
        .filter(|word| !word.starts_with("wait "))
        .map(str::to_string)
        .collect()
}

fn told(pid: u32, wanted: &[&str], when: &str) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let said = said()?;
        let words = guard_says(&lines_of(&said, pid));
        if words == wanted {
            return Ok(());
        }
        if started.elapsed() > HEARD_WITHIN {
            return Err(format!(
                "{when}: the guard told the lock program {words:?} and not {wanted:?}"
            ));
        }
        sleep(POLL);
    }
}

fn says(pid: u32, wanted: &str) -> bool {
    said().is_ok_and(|said| lines_of(&said, pid).contains(&wanted))
}

pub fn presses(keyboard: &mut Keyboard, word: &str) -> Result<(), String> {
    let keys = guarded::keys_of(word).ok_or("the test cannot type its own password")?;
    keys.iter()
        .try_for_each(|key| keyboard.press(&[&key.to_string()]))
}

pub fn types(keyboard: &mut Keyboard, word: &str) -> Result<(), String> {
    presses(keyboard, word)?;
    keyboard.press(&[ENTER])
}

pub struct HeldCheck {
    checker: u32,
    gate: File,
}

impl HeldCheck {
    pub fn of(core: u32, asks: impl FnOnce() -> Result<(), String>) -> Result<Self, String> {
        quiet(Command::new("mkfifo").arg(GATE))?;
        checks_with(&format!(
            "auth optional pam_exec.so quiet /bin/cat {GATE}\n"
        ))?;
        asks()?;
        let started = Instant::now();
        let gate = loop {
            let mut opens = File::options();
            match opens.write(true).custom_flags(WITHOUT_WAITING).open(GATE) {
                Ok(gate) => break gate,
                Err(error) if error.raw_os_error() != Some(NOBODY_READS) => {
                    return Err(format!("cannot open {GATE}: {error}"));
                }
                Err(_) if started.elapsed() > HEARD_WITHIN => {
                    return Err("no password is being checked".to_string());
                }
                Err(_) => sleep(POLL),
            }
        };
        checks_with("")?;
        let guard = guard_of(starter_of(core)?)?;
        match running(guard, &CHECKER)?.as_slice() {
            [checker] => Ok(Self {
                checker: *checker,
                gate,
            }),
            other => Err(format!(
                "one process should check a password, not {other:?}"
            )),
        }
    }

    pub fn goes_on(self, when: &str) -> Result<(), String> {
        let runs = || runs_as(self.checker, &CHECKER);
        if !runs() {
            return Err(format!(
                "{when}: the password is not being checked any more"
            ));
        }
        drop(self.gate);
        let started = Instant::now();
        while runs() {
            if started.elapsed() > HEARD_WITHIN {
                return Err(format!("{when}: the check of a password does not end"));
            }
            sleep(POLL);
        }
        Ok(())
    }
}

fn is(cmdline: &str, words: &[&str]) -> bool {
    cmdline.split_terminator('\0').eq(words.iter().copied())
}

fn runs_as(pid: u32, words: &[&str]) -> bool {
    fs::read_to_string(format!("/proc/{pid}/cmdline")).is_ok_and(|line| is(&line, words))
}

fn running(parent: u32, words: &[&str]) -> Result<Vec<u32>, String> {
    let children = children(parent)?.into_iter();
    Ok(children.filter(|child| runs_as(*child, words)).collect())
}

fn guards(starter: u32) -> Result<Vec<u32>, String> {
    running(starter, &GUARD)
}

fn guards_and_looks(starter: u32) -> Result<Vec<u32>, String> {
    let mut found = guards(starter)?;
    found.extend(running(starter, &LOOK)?);
    Ok(found)
}

fn guard_of(starter: u32) -> Result<u32, String> {
    match guards(starter)?.as_slice() {
        [guard] => Ok(*guard),
        other => Err(format!(
            "one guard should run while the session is locked, not {other:?}"
        )),
    }
}

fn no_guard_is_left(starter: u32) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let left = guards_and_looks(starter)?;
        if left.is_empty() {
            return Ok(());
        }
        if started.elapsed() > HEARD_WITHIN {
            return Err(format!(
                "the session is open and a guard still runs: {left:?}"
            ));
        }
        sleep(POLL);
    }
}

fn lives(bach: &Path, child: &mut Child) -> Result<(), String> {
    let core = child.id();
    let mut app = App::start(child)?;
    app.window_answered()?;
    let starter = starter_of(core)?;
    window_drawn(bach)?;
    opened(bach, READY)?;
    let when = "Bach started";
    told_of_the_lock(bach, &format!("` says: {TROUBLE}"), when)?;
    told_of_the_lock(bach, OURS_IS_MISSING, when)?;
    prepared(1, when)?;
    no_guard_is_left(starter)?;
    locks(bach)?;
    let when = "`bachctl lock` asked for the lock";
    let first = held(bach, None, RESTARTS, when)?;
    let shown = lock_shown(bach, HELD, 2, guarded::PICTURES, &[], when)?;
    let guard = guard_of(starter)?;
    told(first, &[ASKS], when)?;
    another_is_refused("while a guarded lock program holds the lock")?;
    finds_a_fault(bach, &[NOT_WHILE_LOCKED], when)?;
    let mut keyboard = Keyboard::heard_by(|| says(first, guarded::OTHER))?;
    let when = "a wrong password was typed";
    types(&mut keyboard, NOT_IT)?;
    told(first, &[ASKS, CHECKS, ONE_WRONG, ASKS], when)?;
    still_held(bach, first, when)?;

    send(guard, "KILL")?;
    let when = "the guard was killed";
    let second = held(bach, Some(first), RESTARTS - 1, when)?;
    let shown = lock_shown(bach, HELD, 2, guarded::PICTURES, &shown, when)?;
    told(second, &[ONE_WRONG, ASKS], when)?;
    if guard_of(starter)? == guard {
        return Err("the guard that was killed still guards".to_string());
    }
    types(&mut keyboard, NOT_IT)?;
    told(second, &[ONE_WRONG, ASKS, CHECKS, TWO_WRONG, ASKS], when)?;

    unlocks()?;
    let when = "the lock program unlocked without the guard's word";
    let third = held(bach, Some(second), RESTARTS - 2, when)?;
    let shown = lock_shown(bach, HELD, 2, guarded::PICTURES, &shown, when)?;
    told(third, &[TWO_WRONG, ASKS], when)?;

    freeze(third)?;
    let when = "the lock program stood still";
    let fourth = held_within(bach, HELD, Some(third), RESTARTS - 3, SILENCE_NOTICED, when)?;
    lock_shown(bach, HELD, 2, guarded::PICTURES, &shown, when)?;
    told(fourth, &[TWO_WRONG, ASKS], when)?;
    app.answered(when)?;

    types(&mut keyboard, PASSWORD)?;
    opened(bach, READY)?;
    gone(fourth)?;
    no_guard_is_left(starter)?;
    let when = "the right password opened the session";
    app.answered(when)?;
    prepared(2, when)?;

    locks(bach)?;
    let when = "the session was locked again";
    let fifth = held(bach, None, RESTARTS, when)?;
    told(fifth, &[ASKS], when)?;
    types(&mut keyboard, PASSWORD)?;
    opened(bach, READY)?;
    gone(fifth)?;
    no_guard_is_left(starter)?;
    prepared(3, "the session was opened again")?;
    tells_a_misfit(bach)?;
    checks_the_lock(bach)?;
    finds_a_place(bach, starter, &mut keyboard)?;
    never_two_at_once()?;
    say(
        "vm-guest: only the right password, checked by the guard, opened the session of a lock program that cannot open it, also while 48 emergency terminals were open",
    );
    app.stop()
}

fn with_a_terminal(settings: &str) -> String {
    let [program, time] = TERMINAL;
    format!("{settings}emergency-terminal \"{program}\" \"{time}\"\n")
}

fn asks_for_terminals(starter: u32, keyboard: &mut Keyboard) -> Result<Vec<u32>, String> {
    let mut open = Vec::new();
    for pressed in (PRESSED_AT_ONCE..=PRESSES).step_by(PRESSED_AT_ONCE) {
        for _ in 0..PRESSED_AT_ONCE {
            keyboard.press(&EMERGENCY)?;
        }
        let started = Instant::now();
        loop {
            open = running(starter, &TERMINAL)?;
            let recording = fs::read_to_string(BLACK_BOX)
                .map_err(|e| format!("cannot read the black box {BLACK_BOX}: {e}"))?;
            let refused = recording.matches(NOT_OPENED).count();
            if open.len() + refused == pressed {
                break;
            }
            if started.elapsed() > HEARD_WITHIN {
                return Err(format!(
                    "the emergency key was pressed {pressed} times, and Bach opened {} terminals and refused {refused}",
                    open.len()
                ));
            }
            sleep(POLL);
        }
    }
    Ok(open)
}

fn ends_the_terminals(starter: u32) -> Result<(), String> {
    for terminal in running(starter, &TERMINAL)? {
        send(terminal, "KILL")?;
    }
    let started = Instant::now();
    while !running(starter, &TERMINAL)?.is_empty() {
        if started.elapsed() > HEARD_WITHIN {
            return Err("the emergency terminals do not end".to_string());
        }
        sleep(POLL);
    }
    Ok(())
}

fn finds_a_place(bach: &Path, starter: u32, keyboard: &mut Keyboard) -> Result<(), String> {
    let found = locks_beside_the_terminals(bach, starter, keyboard);
    let ended = ends_the_terminals(starter);
    found.and(ended)
}

fn locks_beside_the_terminals(
    bach: &Path,
    starter: u32,
    keyboard: &mut Keyboard,
) -> Result<(), String> {
    read_anew(bach, &with_a_terminal(&settings(&[], RESTARTS)?))?;
    let open = asks_for_terminals(starter, keyboard)?;
    let when = "as many emergency terminals were open as Bach opens";
    let holder = locks(bach)
        .and_then(|()| held(bach, None, RESTARTS, when))
        .map_err(|why| match status(bach) {
            Ok(status) if status.contains(FULL) => {
                format!("the lock found no place beside the emergency terminals: {why}")
            }
            _ => why,
        })?;
    told(holder, &[ASKS], when)?;
    types(keyboard, PASSWORD)?;
    opened(bach, READY)?;
    if open.len() != TERMINALS {
        return Err(format!(
            "{} emergency terminals are open and not {TERMINALS}",
            open.len()
        ));
    }
    let left = running(starter, &TERMINAL)?;
    if left != open {
        return Err(format!(
            "the emergency terminals {open:?} were open before the lock, and {left:?} after it"
        ));
    }
    Ok(())
}

pub fn without_our_lock(bach: &Path) -> Result<PathBuf, String> {
    in_a_folder_of_its_own(bach, PROGRAMS, &["bach-guard"])
}

pub fn guarded(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, true), (2, false)])?;
    forget_layouts()?;
    write_settings(&settings(&[guarded::TROUBLED, TROUBLE], RESTARTS)?)?;
    let run = session(bach, RUN, Ending::Signal("TERM"), NO_BUS, |child| {
        lives(bach, child)
    });
    let mut problems = Vec::new();
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => {
                problems.extend(misrecorded(&recording, &RECORDED));
                problems.extend(kept_secret(&recording));
                if recording.contains(TROUBLE) || recording.contains(OTHER_CONTRACT) {
                    problems.push("the black box holds words of the lock program".to_string());
                }
            }
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
        problems.extend(kept_secret(&run.printed));
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

pub fn kept_secret(text: &str) -> Option<String> {
    [NOT_IT, PASSWORD]
        .iter()
        .any(|typed| text.contains(typed))
        .then(|| "Bach wrote down a password that was typed at the lock".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guard_is_told_from_its_checker_and_from_other_programs() {
        let guard = "bach-guard\0--lock\0";
        let checker = "bach-guard\0--check\0bach-lock\0";
        assert!(is(guard, &GUARD) && is(checker, &CHECKER));
        assert!(!is(guard, &CHECKER) && !is(checker, &GUARD));
        assert!(is("bach-guard\0--look\0", &LOOK) && !is(guard, &LOOK));
        for other in ["bach-guard\0", "xtask\0guarded-lock\0", ""] {
            assert!(!is(other, &GUARD) && !is(other, &CHECKER), "{other:?}");
        }
    }

    #[test]
    fn what_the_guard_said_is_read_without_the_waits() {
        let lines = [
            "guarded-lock: locked",
            "guarded-lock: the guard says ask",
            "guarded-lock: sent a password",
            "guarded-lock: the guard says checking",
            "guarded-lock: the guard says wrong 1",
            "guarded-lock: the guard says wait 2",
            "guarded-lock: the guard says ask",
        ];
        assert_eq!(guard_says(&lines), [ASKS, CHECKS, ONE_WRONG, ASKS]);
    }

    #[test]
    fn a_typed_password_in_what_bach_wrote_is_a_problem() {
        for ordinary in RECORDED {
            assert!(kept_secret(ordinary).is_none());
        }
        assert!(kept_secret("bach: bach-guard and bach-lock run").is_none());
        for typed in [NOT_IT, PASSWORD] {
            assert!(kept_secret(&format!("the lock program said {typed}")).is_some());
        }
        assert!(guarded::keys_of(NOT_IT).is_some() && guarded::keys_of(PASSWORD).is_some());
    }
}

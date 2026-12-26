use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use bach_config::{Command, Lock, LockContract, Locking};
use bach_status::{
    About, Line, LockProgram, LockState, LockStatus, NO_LOCK_LINE, NoLock, OWN_LOCK, OfTheLock,
    Prepared, Status, Unheard, WayBack,
};

use super::console_keys::ConsoleKeys;
use super::machine::{Machine, Process, last_part};
use super::settings::{Files, program_of};
use super::{Finding, Verdict, account, weaker};

const SERVICES: [&str; 2] = ["/etc/pam.d", "/usr/lib/pam.d"];
pub const SERVICE: &str = "bach-lock";
const GUARD: &str = "bach-guard";
const OUR_LOCK: &str = "bach-lock";
const NEED_A_SERVICE: [&str; 2] = ["swaylock", "gtklock"];
const HYPRLOCK: &str = "hyprlock";
const LOCK_PROGRAMS: [&str; 3] = [HYPRLOCK, "swaylock", "gtklock"];
const HYPRIDLE: &str = "hypridle";
const SWAYIDLE: &str = "swayidle";
const IDLE_TOOLS: [&str; 2] = [HYPRIDLE, SWAYIDLE];
const USUAL_MINUTES: u64 = 5;
const ASLEEP: &str = "by itself only when the machine sleeps";
const NONE_RUNS: &str = "no idle tool runs";
const NONE_IS_STARTED: &str = "no `autostart` line of wm.kdl starts an idle tool that is installed";
const WITHOUT_USE: &str = " without use";
const LOCK_NONE: &str = "`lock none`";
const AFTER_A_LOGIN: &str = "after the next login: ";
const OTHER_SETTINGS: &str = "Bach goes by other settings for the lock than config.kdl has; bachctl status shows them, and this check is about those";
const READ_AGAIN: &str = "run bachctl config reload and then this check again; the line `settings:` of bachctl status says what Bach runs with";
const FILE_IS_BROKEN: &str = "config.kdl cannot be used, so Bach goes by the settings for the lock that it had before; bachctl status shows them, and this check is about those";
const NO_APP_HOLDS: &str = "no app can hold it off";
const TAKE_IT_OUT: &str = "take that program out of your session if Bach shall hear them";
const HYPRLOCK_MAY_CRASH: &str = "whether hyprlock works with its settings: in Bach it can crash before it locks when `path = screenshot` or one of its fades is on";
pub const LOOKS_AGAIN: &str = "repair that, then run bachctl lock check, and Bach looks again; a file of its own that it could not use when it started counts only after you log out and in again";
const MAY_BE_OLD: &str = "what Bach found when it last asked, which may be repaired by now";
const NOT_LOOKED_AT: &str = "its lock program checks the password by itself, so Bach cannot ask it, and nobody looked whether it is installed";
const LOG_IN_ANEW: &str = "log out and in again, because Bach takes this file only when it starts";

pub struct Lack {
    pub what: String,
    pub fix: String,
}

fn locker(machine: &Machine) -> Option<&LockStatus> {
    machine.status()?.locker.as_ref()
}

fn is_ours(program: &LockProgram) -> bool {
    !matches!(program, LockProgram::Named(_))
}

fn ours_did_not_fit(locker: &LockStatus) -> bool {
    let mut misfits = locker.misfits.iter();
    locker.is_locked() && misfits.any(|(program, _)| is_ours(program))
}

fn ours_can_open(locker: &LockStatus) -> bool {
    let stands_in = matches!(locker.program, Some(LockProgram::StandsInFor(_)));
    let has_a_starter = locker.back != WayBack::NoStarter;
    let comes = match locker.state {
        LockState::Ready => stands_in && has_a_starter,
        LockState::GaveUp => false,
        LockState::Held | LockState::Starting | LockState::AfterTheSleep if locker.by_hand => {
            locker.program.as_ref().is_some_and(is_ours) && has_a_starter && locker.left > 0
        }
        _ => stands_in,
    };
    comes && !ours_did_not_fit(locker)
}

fn found_beforehand(locker: &LockStatus) -> bool {
    let stands_in = matches!(locker.program, Some(LockProgram::StandsInFor(_)));
    let fails = locker
        .prepared
        .as_ref()
        .and_then(Prepared::misfit)
        .is_some();
    locker.back != WayBack::NoStarter && (stands_in || fails)
}

fn asked_in_vain(machine: &Machine) -> bool {
    machine.lock_check_failed() && !is_locked(machine)
}

fn may_be_old(machine: &Machine) -> impl Fn(OfTheLock) -> bool {
    let asked_in_vain = asked_in_vain(machine);
    let stands = locker(machine).is_some_and(found_beforehand);
    move |part| {
        let was_found = match part {
            OfTheLock::Stands => stands,
            OfTheLock::Guard | OfTheLock::ProgramSays | OfTheLock::CouldNotStandIn => true,
            _ => false,
        };
        asked_in_vain && was_found
    }
}

fn ours_fails(machine: &Machine) -> bool {
    let old = may_be_old(machine);
    let lines = machine.status().map(Status::lines).unwrap_or_default();
    let counts = |line: &Line| match line.about {
        About::Lock(part @ (OfTheLock::Guard | OfTheLock::CouldNotStandIn)) => !old(part),
        _ => false,
    };
    lines.iter().any(counts) || locker(machine).is_some_and(ours_did_not_fit)
}

pub fn service(machine: &Machine, name: &str) -> Option<PathBuf> {
    let files = SERVICES.iter().map(|folder| Path::new(folder).join(name));
    files.into_iter().find(|file| machine.is_there(file))
}

fn has_service(machine: &Machine, name: &str) -> bool {
    service(machine, name).is_some()
}

fn folder_of_bach(machine: &Machine, basis: Basis) -> Option<PathBuf> {
    if machine.seen().is_some() && basis.is_bach() {
        machine.folder_of_the_bach_that_runs()
    } else {
        machine.folder_of_the_installed_bach()
    }
}

fn lack_in(machine: &Machine, folder: &Path, what: &str, name: &str) -> Option<Lack> {
    let file = folder.join(name);
    if machine.runs(&file) {
        return None;
    }
    let how = if machine.is_there(&file) {
        "cannot be started"
    } else {
        "is missing"
    };
    let build = machine.mends(&format!(
        "cargo build --release -p {name}, and put it beside bach"
    ));
    Some(Lack {
        what: format!("{what} {how} ({})", file.display()),
        fix: match machine.seen() {
            Some(_) => format!("{build}; then {LOG_IN_ANEW}"),
            None => build,
        },
    })
}

fn ours_may_come(lock: &Lock) -> bool {
    match lock.contract {
        LockContract::Guarded => true,
        LockContract::Plain => lock.fallback && lock.restarts != Some(0),
    }
}

#[derive(Clone, Copy)]
enum Basis {
    Bach { saved_too: bool },
    Files,
}

impl Basis {
    fn is_bach(self) -> bool {
        matches!(self, Basis::Bach { .. })
    }
}

struct Ours {
    lacks_of_the_guard: Vec<Lack>,
    lack_of_the_lock: Option<Lack>,
    unseen: bool,
    failed: bool,
    unasked: bool,
    account: Option<String>,
}

impl Ours {
    fn on(machine: &Machine, lock: &Lock, basis: Basis) -> Ours {
        let folder = folder_of_bach(machine, basis);
        let beside = |what, name| lack_in(machine, folder.as_ref()?, what, name);
        let service = (!has_service(machine, SERVICE)).then(|| Lack {
            what: "the file that tells the system how Bach checks your password is missing (/etc/pam.d/bach-lock)".to_string(),
            fix: machine.mends("sudo install -Dm644 share/pam.d/bach-lock /etc/pam.d/bach-lock"),
        });
        let guard = beside("Bach's password guard", GUARD);
        let asked = ours_may_come(lock).then(|| account::lack_of(machine));
        let (account, unknown) = match asked.unwrap_or(Ok(None)) {
            Ok(lack) => (lack, None),
            Err(why) => (None, Some(why)),
        };
        let lacks = service.into_iter().chain(guard).chain(account);
        Ours {
            lacks_of_the_guard: lacks.collect(),
            lack_of_the_lock: beside("Bach's own lock screen", OUR_LOCK),
            unseen: folder.is_none(),
            failed: basis.is_bach() && ours_fails(machine),
            unasked: basis.is_bach() && asked_in_vain(machine),
            account: unknown,
        }
    }

    fn first_lack(self) -> Option<Lack> {
        let mut lacks = self.lacks_of_the_guard.into_iter();
        lacks.next().or(self.lack_of_the_lock)
    }

    fn takes_the_place(&self, lock: &Lock) -> bool {
        ours_may_come(lock)
            && !self.unseen
            && !self.failed
            && self.lacks_of_the_guard.is_empty()
            && self.lack_of_the_lock.is_none()
    }

    fn left_out(self, lock: &Lock) -> Vec<Finding> {
        if !ours_may_come(lock) {
            return Vec::new();
        }
        let mut needed = Vec::new();
        let mut to_stand_in = Vec::new();
        match lock.contract {
            LockContract::Guarded => needed.extend(self.lacks_of_the_guard),
            LockContract::Plain => to_stand_in.extend(self.lacks_of_the_guard),
        }
        match &lock.program {
            None => needed.extend(self.lack_of_the_lock),
            Some(_) => to_stand_in.extend(self.lack_of_the_lock),
        }
        let needed = needed.into_iter().map(|lack| {
            Finding::problem(format!("{}, so a lock could not be opened", lack.what))
                .fixed_by(lack.fix)
        });
        let program = lock.program.iter().map(|named| named.program.as_str());
        let program = program.collect::<String>();
        let to_stand_in = to_stand_in.into_iter().map(|lack| {
            Finding::warning(format!(
                "{}, so nothing can stand in for `{program}` when it keeps failing",
                lack.what
            ))
            .fixed_by(lack.fix)
        });
        let unseen = self.unseen.then(|| {
            Finding::not_checked(format!(
                "whether `{GUARD}` and `{OUR_LOCK}` are there: they belong beside bach, and where that lies is not known"
            ))
        });
        let account = self.account.map(|why| {
            Finding::not_checked(format!(
                "whether your account has a password that opens the lock: {why}"
            ))
        });
        let unknown = unseen.into_iter().chain(account);
        needed.chain(to_stand_in).chain(unknown).collect()
    }
}

fn of_the_program(machine: &Machine, lock: &Lock, program: &str, ours: &Ours) -> Option<Finding> {
    if machine.program(program).is_none() {
        let missing = format!("the lock program `{program}` is not installed");
        let finding = match ours.takes_the_place(lock) {
            true if ours.unasked => Finding::warning(format!(
                "{missing}, and whether Bach's own lock can take its place is not known"
            )),
            true => Finding::warning(format!("{missing}, so Bach's own lock takes its place")),
            false => Finding::problem(format!(
                "{missing}, so a locked session could not be opened"
            )),
        };
        return Some(finding.fixed_by("install it, or name another one in the `lock` block"));
    }
    let name = last_part(program);
    let lacks_its_service = lock.contract == LockContract::Plain
        && NEED_A_SERVICE.contains(&name)
        && !has_service(machine, name);
    lacks_its_service.then(|| {
        Finding::problem(format!(
            "{name} cannot check a password: there is no /etc/pam.d/{name}, so a locked session could not be opened"
        ))
        .fixed_by(format!("install the package `{name}` anew, which brings the file"))
    })
}

fn when(lock: &Lock) -> String {
    match lock.after_minutes.unwrap_or(USUAL_MINUTES) {
        0 => ASLEEP.to_string(),
        1 => format!("after a minute{WITHOUT_USE}"),
        minutes => format!("after {minutes} minutes{WITHOUT_USE}"),
    }
}

struct Used {
    command: Option<String>,
    when: String,
    no_app_holds: bool,
}

impl Used {
    fn of(lock: &Lock) -> Used {
        Used {
            command: lock.program.as_ref().map(Command::shown),
            when: when(lock),
            no_app_holds: !lock.apps_hold_it_off(),
        }
    }

    fn finding(&self) -> Finding {
        let sure = match self.no_app_holds {
            true => format!(", and {NO_APP_HOLDS}"),
            false => String::new(),
        };
        let when = format!("{}{sure}", self.when);
        let (with, brief) = match &self.command {
            None => ("its own lock screen".to_string(), OWN_LOCK),
            Some(command) => (format!("`{command}`"), name_of(command)),
        };
        Finding::fine(format!("Bach locks with {with}, {when}"))
            .in_short(format!("{brief}, {when}"))
    }
}

enum Told {
    Says(Locking),
    NotRead(String),
    Nothing,
}

impl Told {
    fn in_status(status: &Status) -> Told {
        let words = status.lock_line.as_deref().unwrap_or("none");
        if words == NO_LOCK_LINE {
            return Told::Says(Locking::Unsaid);
        }
        let read = bach_config::read(format!("version 1\n{words}\n").as_bytes());
        match read.map(|settings| settings.lock) {
            Err(_) | Ok(Locking::Unsaid) => Told::NotRead(format!(
                "bachctl cannot read the settings for the lock that Bach goes by: {words}"
            )),
            Ok(says) => Told::Says(says),
        }
    }

    fn by(machine: &Machine) -> Told {
        machine.status().map_or(Told::Nothing, Told::in_status)
    }
}

pub fn may_lock(status: &Status) -> bool {
    !matches!(Told::in_status(status), Told::Says(Locking::Never))
}

fn why_no_lock(machine: &Machine) -> Option<&NoLock> {
    machine.status()?.why_no_lock_by_itself()
}

enum By {
    Block(Lock),
    Unasked,
    NotByItself(NoLock),
    Never,
}

impl By {
    fn of(machine: &Machine, says: &Locking, basis: Basis) -> By {
        match says {
            Locking::With(lock) => By::Block(lock.clone()),
            Locking::Never => By::Never,
            Locking::Unsaid if basis.is_bach() => {
                why_no_lock(machine).map_or(By::Unasked, |why| By::NotByItself(why.clone()))
            }
            Locking::Unsaid => Ours::on(machine, &Lock::default(), basis)
                .first_lack()
                .map_or(By::Unasked, |lack| {
                    By::NotByItself(NoLock::Because(lack.what))
                }),
        }
    }

    fn lock(self) -> Option<Lock> {
        match self {
            By::Block(lock) => Some(lock),
            By::Unasked => Some(Lock::default()),
            By::NotByItself(_) | By::Never => None,
        }
    }
}

fn is_locked(machine: &Machine) -> bool {
    machine.status().is_some_and(Status::is_locked)
}

fn is_plain(status: &Status) -> bool {
    let has_a_program = |locker: &LockStatus| !locker.is_locked() && locker.program.is_some();
    let lines = status.lines();
    let mut stands = lines
        .iter()
        .filter(|line| line.about == About::Lock(OfTheLock::Stands));
    status.locker.as_ref().is_some_and(has_a_program) && !stands.any(Line::is_degraded)
}

fn speaks_for_itself(machine: &Machine) -> bool {
    machine.status().is_some_and(|status| {
        let says_something = status.locker.is_some() || status.why_no_lock_by_itself().is_some();
        (status.is_locked() || says_something) && !is_plain(status)
    })
}

fn name_of(command: &str) -> &str {
    let mut words = match command.strip_prefix('"') {
        Some(quoted) => quoted.split('"'),
        None => command.split(' '),
    };
    last_part(words.next().unwrap_or(command))
}

fn named(machine: &Machine, lock: &Lock, basis: Basis) -> Vec<Finding> {
    let program = lock.program.as_ref().map(|named| named.program.as_str());
    let ours = Ours::on(machine, lock, basis);
    let lacks = program.and_then(|program| of_the_program(machine, lock, program, &ours));
    let is_used = lacks.is_none();
    let mut findings: Vec<Finding> = lacks.into_iter().chain(ours.left_out(lock)).collect();
    let sure = |finding: &Finding| [Verdict::Fine, Verdict::Warning].contains(&finding.verdict);
    let used = Used::of(lock);
    let told = basis.is_bach() && speaks_for_itself(machine);
    if !told && is_used && findings.iter().all(sure) {
        findings.insert(0, used.finding());
    }
    if is_used && program.is_some_and(|program| last_part(program) == HYPRLOCK) {
        findings.push(Finding::not_checked(HYPRLOCK_MAY_CRASH));
    }
    findings
}

fn idle_tools_that_run(machine: &Machine) -> Vec<&Process> {
    let Some(seen) = machine.seen() else {
        return Vec::new();
    };
    let idle = |process: &&Process| IDLE_TOOLS.contains(&process.name());
    let running = machine.processes.iter().filter(idle);
    running
        .filter(|process| machine.is_of(seen, process))
        .collect()
}

fn idle_tool(machine: &Machine, files: &Files, basis: Basis) -> Option<&'static str> {
    let mut names = IDLE_TOOLS.into_iter();
    match basis {
        Basis::Bach { .. } => {
            let running = idle_tools_that_run(machine);
            names.find(|name| running.iter().any(|process| process.name() == *name))
        }
        Basis::Files => {
            let home = machine.home();
            let commands = files.started_with_bach();
            let programs = commands.iter().filter_map(|one| program_of(one, &home));
            let there: Vec<String> = programs
                .filter(|program| machine.program(program).is_some())
                .collect();
            names.find(|name| there.iter().any(|program| last_part(program) == *name))
        }
    }
}

fn by_itself(lock: &Lock) -> String {
    match when(lock) {
        when if when == ASLEEP => "before the machine sleeps".to_string(),
        when => format!("{when} and before the machine sleeps"),
    }
}

fn beside_ours(machine: &Machine, files: &Files, lock: &Lock, basis: Basis) -> Vec<Finding> {
    let home = machine.home();
    let commands = files.started_by_bach_wm();
    let programs = commands.iter().filter_map(|one| program_of(one, &home));
    let names: BTreeSet<String> = programs
        .map(|program| last_part(&program).to_string())
        .filter(|name| LOCK_PROGRAMS.contains(&name.as_str()))
        .collect();
    let started = names.into_iter().map(|name| {
        Finding::warning(format!(
            "a line of wm.kdl starts {name} itself, and Bach refuses that lock when it goes by a `lock` block or the session is locked already"
        ))
        .fixed_by("let that line run `bachctl lock` instead")
    });
    let idle = idle_tool(machine, files, basis).map(|tool| {
        Finding::not_checked(format!(
            "whether {tool} starts a lock beside Bach's: bachctl does not read its settings. Let it run `bachctl lock`, or take it out: Bach locks by itself {}",
            by_itself(lock)
        ))
    });
    started.chain(idle).collect()
}

fn not_ours(machine: &Machine, files: &Files, why: &NoLock, basis: Basis) -> Finding {
    let says = match idle_tool(machine, files, basis) {
        Some(tool) => format!(
            "locking is left to {tool}, if its settings say so, because {}",
            why.says()
        ),
        None => format!("nothing locks the screen by itself: {}", why.why()),
    };
    if *why == NoLock::NotDecided {
        return Finding::not_checked(says);
    }
    let lack = Ours::on(machine, &Lock::default(), basis).first_lack();
    Finding::warning(says).fixed_by(lack.map_or_else(|| LOOKS_AGAIN.to_string(), |lack| lack.fix))
}

fn never(machine: &Machine, files: &Files, basis: Basis) -> Finding {
    let (whose, no_tool, fix) = match basis {
        Basis::Files => ("config.kdl says", NONE_IS_STARTED, true),
        Basis::Bach { saved_too: true } => ("config.kdl says", NONE_RUNS, true),
        Basis::Bach { saved_too: false } => {
            ("the settings that Bach runs with say", NONE_RUNS, false)
        }
    };
    let finding = match idle_tool(machine, files, basis) {
        Some(tool) => Finding::not_checked(format!(
            "whether {tool} locks the screen: {whose} {LOCK_NONE}, and bachctl does not read the settings of {tool}"
        )),
        None => Finding::warning(format!(
            "nothing locks the screen by itself: {whose} {LOCK_NONE}, and {no_tool}"
        )),
    };
    match finding.verdict == Verdict::Warning && fix {
        true => finding.fixed_by("take that line out, and Bach locks with its own lock screen when your password can open it"),
        false => finding,
    }
}

pub fn told_by_bach(machine: &Machine) -> Vec<Finding> {
    told(machine, true)
}

fn told(machine: &Machine, why_nothing_locks: bool) -> Vec<Finding> {
    let Some(status) = machine.status() else {
        return Vec::new();
    };
    let alone = speaks_for_itself(machine) || !matches!(Told::in_status(status), Told::Says(_));
    let lines = status.lines().into_iter();
    let found = lines.filter_map(|line| match line.about {
        About::ScreensHeldOverTheBus => {
            let finding = Finding::warning(line.plain());
            Some(match status.awake.unheard {
                Some(Unheard::Another { .. }) => finding.fixed_by(TAKE_IT_OUT),
                _ => finding,
            })
        }
        About::Lock(part) => of_the_lock(machine, status, part, &line, (alone, why_nothing_locks)),
        _ => None,
    });
    found.collect()
}

fn of_the_lock(
    machine: &Machine,
    status: &Status,
    part: OfTheLock,
    line: &Line,
    (alone, why_nothing_locks): (bool, bool),
) -> Option<Finding> {
    let (says, plain) = (line.says(), line.plain());
    let finding = match part {
        OfTheLock::NoAppHolds => {
            return alone.then(|| Finding::fine(plain).in_short("no app can hold the lock off"));
        }
        OfTheLock::HeldOff | OfTheLock::WasDue => {
            return Some(Finding::fine(plain).in_short(says));
        }
        OfTheLock::Stands if status.is_locked() && !line.is_degraded() => {
            return Some(Finding::fine(plain).in_short("the session is locked"));
        }
        OfTheLock::Stands if status.why_no_lock_by_itself().is_some() => {
            let finding = || Finding::warning(plain).fixed_by(LOOKS_AGAIN);
            return why_nothing_locks.then(finding);
        }
        _ if may_be_old(machine)(part) => {
            return Some(Finding::not_checked(format!("{MAY_BE_OLD}: {plain}")));
        }
        OfTheLock::Guard => Finding::problem(plain).fixed_by(LOOKS_AGAIN),
        OfTheLock::CouldNotStandIn => Finding::warning(plain).fixed_by(LOOKS_AGAIN),
        OfTheLock::ProgramSays | OfTheLock::OpenElsewhere | OfTheLock::TheLoginLacks => {
            Finding::warning(plain)
        }
        OfTheLock::Stands | OfTheLock::Rest if line.is_degraded() => {
            let is = |so: fn(&LockStatus) -> bool| {
                part == OfTheLock::Stands && locker(machine).is_some_and(so)
            };
            let finding = match is(ours_can_open) {
                true => Finding::warning(plain),
                false => Finding::problem(plain),
            };
            match is(found_beforehand) || is(ours_did_not_fit) {
                true => finding.fixed_by(LOOKS_AGAIN),
                false => finding,
            }
        }
        OfTheLock::Stands if alone && is_plain(status) => {
            return Some(Finding::fine(plain).in_short(says));
        }
        OfTheLock::Stands | OfTheLock::Rest => return None,
    };
    Some(finding)
}

pub enum NoCheck {
    NotKnown(String),
    NoLock(String),
}

pub fn asked(machine: &Machine) -> Result<String, NoCheck> {
    let who = machine.lock_asked().map_err(NoCheck::NotKnown)?;
    match Told::by(machine) {
        Told::Says(Locking::With(lock))
            if lock.contract == LockContract::Plain && machine.hidden().is_some() =>
        {
            Err(NoCheck::NotKnown(NOT_LOOKED_AT.to_string()))
        }
        Told::NotRead(why) => Err(NoCheck::NotKnown(why)),
        Told::Says(_) | Told::Nothing => match why_no_lock(machine) {
            Some(why) => Err(NoCheck::NoLock(why.says())),
            None => Ok(who),
        },
    }
}

pub fn not_known(machine: &Machine) -> Option<Finding> {
    let seen = machine.seen()?;
    if seen.status.is_ok() && seen.asked.is_none() {
        return None;
    }
    match asked(machine) {
        Err(NoCheck::NotKnown(why)) => Some(Finding::not_checked(format!(
            "whether the next lock would work: {why}"
        ))),
        Err(NoCheck::NoLock(_)) | Ok(_) => None,
    }
}

fn judged(machine: &Machine, files: &Files, says: &Locking, basis: Basis) -> Vec<Finding> {
    match By::of(machine, says, basis) {
        By::Block(lock) => {
            let mut findings = named(machine, &lock, basis);
            findings.extend(beside_ours(machine, files, &lock, basis));
            findings
        }
        By::Unasked => {
            let mut findings = named(machine, &Lock::default(), basis);
            findings.extend(beside_ours(machine, files, &Lock::default(), basis));
            findings
        }
        By::NotByItself(why) => vec![not_ours(machine, files, &why, basis)],
        By::Never => vec![never(machine, files, basis)],
    }
}

fn unlike_the_file(files: &Files, says: &Locking) -> Option<Finding> {
    let Some(saved) = files.lock() else {
        let fix = "correct the file; `bachctl config check` checks it again";
        return Some(Finding::warning(FILE_IS_BROKEN).fixed_by(fix));
    };
    (saved != says).then(|| Finding::warning(OTHER_SETTINGS).fixed_by(READ_AGAIN))
}

fn after_a_login(finding: Finding) -> Finding {
    let later = |says: String| format!("{AFTER_A_LOGIN}{says}");
    Finding {
        says: later(finding.says),
        brief: finding.brief.map(later),
        ..finding
    }
}

fn stands(machine: &Machine, files: &Files, by: Told) -> Vec<Finding> {
    let told = || told(machine, false).into_iter();
    let (mut found, other) = match by {
        Told::Says(says) => {
            let other = unlike_the_file(files, &says);
            let saved_too = other.is_none();
            let found = judged(machine, files, &says, Basis::Bach { saved_too });
            (found, other)
        }
        Told::NotRead(why) => {
            let not_read = Finding::not_checked(format!("the lock: {why}"));
            return told().chain([not_read]).collect();
        }
        Told::Nothing => {
            return match files.lock() {
                None => vec![Finding::not_checked("the lock: config.kdl cannot be read")],
                Some(saved) => {
                    let found = judged(machine, files, saved, Basis::Files).into_iter();
                    match machine.seen() {
                        Some(_) => found.map(after_a_login).collect(),
                        None => found.collect(),
                    }
                }
            };
        }
    };
    found.extend(other);
    if speaks_for_itself(machine) {
        told().chain(found).collect()
    } else {
        found.into_iter().chain(told()).collect()
    }
}

pub fn findings(machine: &Machine, files: &Files) -> Vec<Finding> {
    let by = Told::by(machine);
    let saved = || By::of(machine, files.lock()?, Basis::Files).lock();
    let keys = match &by {
        Told::Says(says) => {
            let lock = By::of(machine, says, Basis::Bach { saved_too: true }).lock();
            lock.map(|lock| ConsoleKeys::at_the_lock(machine, &lock))
        }
        Told::NotRead(_) => Some(ConsoleKeys::NotKnownOfBach),
        Told::Nothing if machine.runs_no_bach() => {
            saved().map(|lock| ConsoleKeys::at_the_lock(machine, &lock))
        }
        Told::Nothing => saved().map(|_| ConsoleKeys::NotKnownOfBach),
    };
    let mut findings = stands(machine, files, by);
    if let Some(keys) = keys {
        findings.extend(weaker::findings(machine, &keys));
    }
    findings
}

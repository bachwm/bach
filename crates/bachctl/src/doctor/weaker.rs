use super::commands::waiting_shell;
use super::console_keys::{ConsoleKeys, Lead};
use super::machine::{Machine, Process};
use super::sysrq::once_bach_ends;
use super::units::{self, Unit};
use super::{Finding, consoles, keyboards, login_screens};

const ABOVE_MOST: usize = 32;
const DEBUG_SHELL: &str = "debug-shell.service";
const ITS_CONSOLE: u32 = 9;
const LOGIN_SCREEN: &str = "display-manager.service";
const BENEATH: &str = "whether a shell is still open beneath Bach";
const LETS_IN: &str =
    "whether a text console or the login screen lets somebody in without a password";
const ROOT_SHELL: &str = "whether systemd's debug shell is switched on";
const NO_WAY_PAST: &str = "no way past the lock was found: programs of yours may not read the keyboards, and neither a text console nor the login screen lets anybody in without a password";

fn shell_above<'a>(machine: &'a Machine, bach: &Process) -> Result<Option<(&'a str, u32)>, String> {
    let mut pid = bach.pid;
    for _ in 0..ABOVE_MOST {
        let Some(above) = machine.parent_of(pid)? else {
            return Ok(None);
        };
        if let Some(shell) = waiting_shell(&above.words) {
            return Ok(Some((shell, above.pid)));
        }
        pid = above.pid;
    }
    Err(format!(
        "more than {ABOVE_MOST} programs started each other"
    ))
}

fn shell_beneath(machine: &Machine) -> Option<Finding> {
    let pid = machine.seen()?.pid;
    let bach = machine.processes.iter().find(|one| one.pid == pid)?;
    if !bach.words.iter().any(|word| word == "--tty") {
        return None;
    }
    let (shell, pid) = match shell_above(machine, bach) {
        Ok(found) => found?,
        Err(why) => return Some(not_checked(BENEATH, why)),
    };
    let why = format!(
        "Bach was started from a shell that is still open beneath it (`{shell}`, process {pid}), so whoever sits at the locked screen has that shell"
    );
    let found = once_bach_ends(machine, &why, None);
    Some(found.fixed_by(
        "start Bach from a login screen, or with `exec` before it, so that the shell is gone",
    ))
}

fn root_shell(unit: &Unit, keys: &ConsoleKeys) -> Result<Option<Finding>, String> {
    if !unit.is_there()? || !(unit.runs()? || unit.is_enabled()?) {
        return Ok(None);
    }
    let also = match keys.lead_to(ITS_CONSOLE) {
        Lead::There(_) => "also while the screen is locked",
        Lead::Nowhere => {
            "and only `console-keys no` keeps whoever sits at the locked screen from it"
        }
        Lead::NotKnown => "perhaps also while the screen is locked",
    };
    let finding = Finding::problem(format!(
        "systemd's debug shell is switched on: a text console, usually Ctrl+Alt+F{ITS_CONSOLE}, has a shell with every right and asks for no password, {also}"
    ));
    Ok(Some(finding.fixed_by(format!("sudo systemctl disable --now {DEBUG_SHELL}, and take systemd.debug_shell out of the kernel's options if it stands there"))))
}

fn not_checked(what: &str, why: String) -> Finding {
    Finding::not_checked(format!("{what}: {why}"))
}

fn without_a_password(machine: &Machine, keys: &ConsoleKeys) -> Vec<Finding> {
    let names = [DEBUG_SHELL, LOGIN_SCREEN].map(str::to_string).into_iter();
    let names: Vec<String> = names.chain(consoles::units()).collect();
    let units = match units::asked(machine, &names) {
        Ok(units) => units,
        Err(why) => return vec![not_checked(LETS_IN, why)],
    };
    let [debug_shell, login_screen, consoles @ ..] = units.as_slice() else {
        return Vec::new();
    };
    let root = root_shell(debug_shell, keys);
    let root = root.unwrap_or_else(|why| Some(not_checked(ROOT_SHELL, why)));
    let login = login_screens::that_ask_nothing(machine, login_screen);
    let consoles = consoles::beside_the_lock(machine, consoles, keys);
    root.into_iter().chain(consoles).chain(login).collect()
}

pub fn findings(machine: &Machine, keys: &ConsoleKeys) -> Vec<Finding> {
    let mut findings: Vec<Finding> = shell_beneath(machine).into_iter().collect();
    findings.extend(without_a_password(machine, keys));
    findings.extend(keys.passed_by());
    findings.extend(keyboards::that_can_be_read(machine));
    if findings.is_empty() {
        findings.push(Finding::fine(NO_WAY_PAST).in_short("no way past it found"));
    }
    findings.extend(keys.price());
    findings
}

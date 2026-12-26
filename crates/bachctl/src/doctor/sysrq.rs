use std::path::Path;

use super::Finding;
use super::machine::Machine;

const FILE: &str = "/proc/sys/kernel/sysrq";
const OPTIONS: &str = "/proc/cmdline";
const ALWAYS: &str = "sysrq_always_enabled";
const ALL: u32 = 1;
const EVERYTHING: u32 = 510;
const FOR_KEYBOARDS: u32 = 4;
const FOR_SIGNALS: u32 = 64;
const END_EVERYTHING: &str = "Alt+SysRq+E";
const GIVE_THE_CONSOLE_ITS_KEYS: &str = "Alt+SysRq+R";
pub const END_A_CONSOLE: &str = "Alt+SysRq+K";

pub struct WayAround {
    pub keys: &'static str,
    pub fix: String,
}

fn is_always_on(machine: &Machine) -> Result<bool, String> {
    let options = machine.read(Path::new(OPTIONS))?.unwrap_or_default();
    let options = String::from_utf8_lossy(&options);
    let mut options = options.split_whitespace();
    Ok(options.any(|option| option.starts_with(ALWAYS)))
}

fn allowed(machine: &Machine) -> Result<u32, String> {
    if is_always_on(machine)? {
        return Ok(EVERYTHING);
    }
    let Some(told) = machine.read(Path::new(FILE))? else {
        return Ok(0);
    };
    let told = String::from_utf8_lossy(&told);
    match told.trim().parse() {
        Ok(ALL) => Ok(EVERYTHING),
        Ok(several) => Ok(several & EVERYTHING),
        Err(_) => Err(format!("{FILE} does not say it")),
    }
}

pub fn to_the_consoles(machine: &Machine) -> Result<Option<WayAround>, String> {
    let told = allowed(machine)?;
    let mut keys = [
        (FOR_KEYBOARDS, GIVE_THE_CONSOLE_ITS_KEYS),
        (FOR_SIGNALS, END_EVERYTHING),
    ]
    .into_iter();
    let Some((_, keys)) = keys.find(|(what, _)| told & what != 0) else {
        return Ok(None);
    };
    let fix = match is_always_on(machine)? {
        true => format!("take `{ALWAYS}` out of the kernel's options"),
        false => {
            let left = format!("kernel.sysrq={}", told & !(FOR_KEYBOARDS | FOR_SIGNALS));
            format!(
                "echo {left} | sudo tee -a /etc/sysctl.d/zz-bach.conf && sudo sysctl {left}, and check once more after the next start, since another file can say something else"
            )
        }
    };
    Ok(Some(WayAround { keys, fix }))
}

fn keys_that_end_bach(
    machine: &Machine,
    console: Option<&'static str>,
) -> Result<Option<&'static str>, String> {
    let told = allowed(machine)?;
    let of_the_console = console.map(|keys| (FOR_KEYBOARDS, keys));
    let mut keys = [(FOR_SIGNALS, END_EVERYTHING)]
        .into_iter()
        .chain(of_the_console);
    let keys = keys.find(|(what, _)| told & what != 0);
    Ok(keys.map(|(_, keys)| keys))
}

pub fn once_bach_ends(machine: &Machine, why: &str, console: Option<&'static str>) -> Finding {
    let says = format!("{why} once Bach ends");
    match keys_that_end_bach(machine, console) {
        Ok(Some(keys)) => Finding::problem(format!(
            "{says}, and the keys {keys} end it on this computer (kernel.sysrq)"
        )),
        Ok(None) => Finding::warning(says),
        Err(why) => Finding::warning(format!(
            "{says}; whether keys end it on this computer is not known: {why}"
        )),
    }
}

use std::path::Path;

use super::Finding;
use super::machine::{Machine, last_part};
use super::units::Unit;
use crate::login;

const GREETD: &str = "greetd";
const READS_FIRST: [&str; 2] = ["/etc/greetd/greetd.conf", "/etc/greetd/config.toml"];
const LETS_IN: &str = "whether the login screen lets somebody in without a password";

fn is_bach_s(machine: &Machine) -> Result<bool, String> {
    for file in READS_FIRST {
        if let Some(bytes) = machine.read(Path::new(file))? {
            return Ok(login::asks_for_a_password(&String::from_utf8_lossy(&bytes)));
        }
    }
    Ok(false)
}

fn not_known(machine: &Machine, unit: &Unit) -> Result<Option<String>, String> {
    if !unit.is_there()? {
        return Ok(None);
    }
    let started = unit.starts(machine)?;
    let program = last_part(&started.program);
    if program == GREETD && started.words.len() == 1 && is_bach_s(machine)? {
        return Ok(None);
    }
    Ok(Some(format!(
        "bachctl does not read the settings of `{program}`; look there for a login that happens by itself"
    )))
}

pub fn that_ask_nothing(machine: &Machine, unit: &Unit) -> Option<Finding> {
    let why = not_known(machine, unit).unwrap_or_else(Some)?;
    Some(Finding::not_checked(format!("{LETS_IN}: {why}")))
}

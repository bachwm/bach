use super::Finding;
use super::machine::{Machine, last_part};
use super::settings::{Files, program_of};

const BACH_POWER: &str = "bach-power";
const NOTICES: &str = "org.freedesktop.Notifications";
const BUS: &str = "org.freedesktop.DBus";

pub fn findings(machine: &Machine, files: &Files) -> Vec<Finding> {
    let mut findings: Vec<Finding> = files
        .power
        .finding("bach-power check")
        .into_iter()
        .collect();
    let home = machine.home();
    let started = files
        .started_with_bach()
        .iter()
        .filter_map(|command| program_of(command, &home))
        .any(|program| last_part(&program) == BACH_POWER);
    let runs = machine.processes.iter().any(|one| one.name() == BACH_POWER);
    if started || runs {
        findings.push(notices(machine));
    } else if files.power.values().is_some() {
        findings.push(
            Finding::warning("power.kdl changes nothing, since nothing starts bach-power")
                .fixed_by("add the line `autostart \"bach-power\"` to wm.kdl"),
        );
    }
    findings
}

fn asks(machine: &Machine, question: &[&str]) -> Result<String, String> {
    let call = [
        "--user",
        "--timeout=2",
        "call",
        BUS,
        "/org/freedesktop/DBus",
        BUS,
    ];
    machine.asks("busctl", &[&call, question].concat())
}

fn notices(machine: &Machine) -> Finding {
    let shown = asks(machine, &["NameHasOwner", "s", NOTICES]).and_then(|runs| {
        if runs.trim() == "b true" {
            return Ok(true);
        }
        let quoted = format!("\"{NOTICES}\"");
        asks(machine, &["ListActivatableNames"])
            .map(|names| names.split_whitespace().any(|name| name == quoted))
    });
    match shown {
        Ok(true) => Finding::fine("a program shows the warnings of bach-power about the battery")
            .in_short("notifications"),
        Ok(false) => Finding::warning(
            "no program shows notifications, so nobody sees the warnings of bach-power about the battery",
        )
        .fixed_by("install one, such as mako, and start it with the line `autostart \"mako\"` in wm.kdl"),
        Err(why) => Finding::not_checked(format!("whether a program shows notifications: {why}")),
    }
}

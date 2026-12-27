use super::Finding;
use super::machine::{Machine, last_part};
use super::settings::{Files, program_of};

const BACH_POWER: &str = "bach-power";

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
    if !started && !runs && files.power.values().is_some() {
        findings.push(
            Finding::warning("power.kdl changes nothing, since nothing starts bach-power")
                .fixed_by("add the line `autostart \"bach-power\"` to wm.kdl"),
        );
    }
    findings
}

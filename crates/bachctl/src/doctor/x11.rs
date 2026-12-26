use bach_status::About;

use super::Finding;
use super::bach::troubles;
use super::machine::{Machine, Package};

const PROGRAMS: [&str; 2] = ["bach-xwayland-satellite", "xwayland-satellite"];

pub fn findings(machine: &Machine) -> Vec<Finding> {
    let mut findings = Vec::new();
    if machine.program("Xwayland").is_none() {
        findings.push(
            Finding::warning("Xwayland is not installed, so older apps made for X11 cannot open")
                .fixed_by(machine.installs(&Package::Xwayland)),
        );
    }
    match PROGRAMS.into_iter().find(|name| machine.program(name).is_some()) {
        None => findings.push(
            Finding::warning("xwayland-satellite is not installed, so older apps made for X11 cannot open")
                .fixed_by(if machine.is_packaged() {
                    machine.mends("")
                } else {
                    machine.installs(&Package::Satellite)
                }),
        ),
        Some(name) if name != "bach-xwayland-satellite" => findings.push(
            Finding::warning("X11 apps run through the installed xwayland-satellite, which lacks Bach's repairs for dragging and sizes")
                .fixed_by(machine.mends("cargo xtask satellite --to a folder in PATH")),
        ),
        Some(_) => {}
    }
    let missing = findings
        .iter()
        .any(|finding| finding.says.contains("cannot open"));
    if let Some(status) = machine.status() {
        if status.x11.is_none() && !missing {
            findings.push(
                Finding::problem("everything for X11 apps is installed, but the running Bach offers them nothing")
                    .fixed_by("leave Bach and start it again; its log says why X11 apps cannot open"),
            );
        }
        findings.extend(told_by_bach(machine));
    }
    if findings.is_empty() {
        findings.push(match machine.status() {
            Some(_) => Finding::fine("older apps made for X11 can open").in_short("can open"),
            None => Finding::fine("the programs that older apps made for X11 need are installed")
                .in_short("programs installed"),
        });
    }
    if machine.status().is_none() {
        findings.push(machine.without_bach("whether Bach offers X11 apps a place to open"));
    }
    findings
}

pub fn told_by_bach(machine: &Machine) -> Vec<Finding> {
    troubles(machine, |about| about == About::X11)
}

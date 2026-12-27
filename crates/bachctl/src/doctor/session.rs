use std::ffi::OsStr;

use super::Finding;
use super::machine::Machine;
use super::settings::Files;

const DISPLAY: &str = "WAYLAND_DISPLAY";
pub const STARTS_ANEW: &str =
    "systemctl --user stop '*xdg-desktop-portal*.service'; they start again when an app asks";
const TELL_THEM: &str =
    "dbus-update-activation-environment --systemd WAYLAND_DISPLAY XDG_CURRENT_DESKTOP DISPLAY";

fn anew(files: &Files) -> &'static str {
    if files.runs_bach_wm() {
        "bachctl wm restart"
    } else {
        TELL_THEM
    }
}

fn named<'a>(told: &'a str, name: &str) -> Option<&'a str> {
    told.lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
}

pub fn is_bach_s(machine: &Machine) -> bool {
    let told = machine.asks("systemctl", &["--user", "show-environment"]);
    told.is_ok_and(|told| {
        machine.display().is_some()
            && named(&told, DISPLAY) == machine.display()
            && named(&told, "XDG_CURRENT_DESKTOP") == Some("Bach")
    })
}

fn systemd(machine: &Machine, files: &Files, bach: &str) -> Finding {
    if machine.program("systemctl").is_none() {
        return Finding::not_checked("which session systemd serves: there is no systemd here");
    }
    let told = match machine.asks("systemctl", &["--user", "show-environment"]) {
        Ok(told) => told,
        Err(why) => return Finding::not_checked(told!("which session systemd serves: {why}")),
    };
    match named(&told, DISPLAY) {
        Some(display) if display == bach => match named(&told, "XDG_CURRENT_DESKTOP") {
            Some("Bach") => Finding::fine("programs that systemd starts open in Bach").in_short("programs open in Bach"),
            _ => Finding::warning("systemd knows Bach's display but takes it for another desktop, so portals may use the wrong settings")
                .fixed_by(anew(files)),
        },
        Some(other) if machine.is_there(&machine.runtime().join(other)) => Finding::problem(told!(
            "systemd serves another session ({other}), so portals and services open there and not in Bach"
        ))
        .fixed_by(format!("end that session, then `{}`", anew(files))),
        _ => Finding::problem("systemd does not know about Bach's session, so portals and services do not find it")
            .fixed_by(anew(files)),
    }
}

fn target(machine: &Machine, files: &Files) -> Option<Finding> {
    machine.program("systemctl")?;
    let state = machine.asks(
        "systemctl",
        &[
            "--user",
            "show",
            "--property=ActiveState",
            "--value",
            "graphical-session.target",
        ],
    );
    let state = match state {
        Ok(state) => state,
        Err(why) => {
            return Some(Finding::not_checked(told!(
                "whether systemd knows that a graphical session runs: {why}"
            )));
        }
    };
    if state.trim() == "active" {
        return Some(
            Finding::fine("systemd knows that a graphical session runs")
                .in_short("systemd knows it"),
        );
    }
    let finding = Finding::warning(
        "systemd does not know that a graphical session runs (graphical-session.target), so some services do not start",
    );
    Some(if files.runs_bach_wm() {
        finding.fixed_by(anew(files))
    } else {
        finding
    })
}

fn portals(machine: &Machine, bach: &str) -> Finding {
    let running: Vec<_> = machine
        .processes
        .iter()
        .filter(|process| process.name().starts_with("xdg-desktop-portal"))
        .collect();
    if running.is_empty() {
        return Finding::fine("no portal runs now; it starts when an app asks for it")
            .in_short("no portal runs yet");
    }
    let mut unclear = 0_usize;
    let mut wrong = Vec::new();
    for process in &running {
        let Some(told) = machine.told(process.pid) else {
            unclear = unclear.saturating_add(1);
            continue;
        };
        if told
            .get(OsStr::new(DISPLAY))
            .is_none_or(|name| name != bach)
        {
            wrong.push(process.name().to_string());
        }
    }
    if !wrong.is_empty() {
        return Finding::problem(told!(
            "portals of another session still run: {}; file dialogs, screen sharing and dark mode may fail in Bach",
            wrong.join(", ")
        ))
        .fixed_by(STARTS_ANEW);
    }
    if unclear > 0 {
        return Finding::not_checked("whose session the running portals serve: they do not tell");
    }
    Finding::fine("the portals that run belong to Bach").in_short("portals")
}

fn failed(machine: &Machine) -> Option<Finding> {
    machine.program("systemctl")?;
    let units = machine.asks(
        "systemctl",
        &[
            "--user",
            "list-units",
            "--state=failed",
            "--no-legend",
            "--plain",
            "--no-pager",
        ],
    );
    let units = match units {
        Ok(units) => units,
        Err(why) => {
            return Some(Finding::not_checked(told!(
                "whether portals or PipeWire failed to start: {why}"
            )));
        }
    };
    let units: Vec<&str> = units
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|unit| {
            ["xdg-desktop-portal", "pipewire", "wireplumber"]
                .iter()
                .any(|name| unit.starts_with(name))
        })
        .collect();
    (!units.is_empty()).then(|| {
        Finding::problem(told!("systemd gave up on {}", units.join(", "))).fixed_by(format!(
            "systemctl --user reset-failed {0} && systemctl --user start {0}",
            units.join(" ")
        ))
    })
}

pub fn of_the_portals(machine: &Machine) -> Vec<Finding> {
    let bach = machine.display();
    bach.map(|bach| portals(machine, bach))
        .into_iter()
        .collect()
}

pub fn findings(machine: &Machine, files: &Files) -> Vec<Finding> {
    let Some(bach) = machine.display() else {
        let mut findings = vec![machine.without_bach("whether the session is Bach's")];
        findings.extend(failed(machine));
        return findings;
    };
    let mut findings = vec![systemd(machine, files, bach)];
    findings.extend(target(machine, files));
    findings.extend(of_the_portals(machine));
    findings.extend(failed(machine));
    findings
}

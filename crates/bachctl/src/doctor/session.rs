use std::ffi::OsStr;
use std::path::Path;

use super::Finding;
use super::machine::Machine;
use super::settings::Files;

const DISPLAY: &str = "WAYLAND_DISPLAY";
const DESKTOP: &str = "XDG_CURRENT_DESKTOP";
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

pub enum Served {
    Bach,
    Misnamed,
    Another(String),
    Nobody,
}

fn is_open(machine: &Machine, display: &str) -> bool {
    let socket = machine.runtime().join(display);
    let bound = machine.text(Path::new("/proc/net/unix"));
    bound.is_some_and(|bound| {
        bound
            .lines()
            .any(|line| line.split_whitespace().last().map(Path::new) == Some(&socket))
    })
}

pub fn served(machine: &Machine, bach: &str) -> Result<Served, String> {
    if machine.program("systemctl").is_none() {
        return Err("there is no systemd here".to_string());
    }
    let told = machine.asks("systemctl", &["--user", "show-environment"])?;
    let desktop = named(&told, DESKTOP).filter(|desktop| !desktop.is_empty());
    Ok(match named(&told, DISPLAY) {
        Some(display) if display == bach => match desktop {
            Some("Bach") => Served::Bach,
            _ => Served::Misnamed,
        },
        Some(other) if !other.is_empty() && is_open(machine, other) => {
            let desktop = desktop.filter(|desktop| *desktop != "Bach");
            Served::Another(desktop.unwrap_or(other).to_string())
        }
        _ => Served::Nobody,
    })
}

fn systemd(files: &Files, served: &Result<Served, String>) -> Finding {
    match served {
        Ok(Served::Bach) => Finding::fine("programs that systemd starts open in Bach")
            .in_short("programs open in Bach"),
        Ok(Served::Misnamed) => Finding::warning(
            "the system takes Bach for another desktop, so screen sharing and file dialogs may use the wrong settings",
        )
        .fixed_by(format!("{TELL_THEM} && {STARTS_ANEW}")),
        Ok(Served::Another(other)) => Finding::problem(told!(
            "another desktop session of yours is still open ({other}); screen sharing, file dialogs and background services may go there and not to Bach"
        ))
        .fixed_by(format!("log out of that session, then `{}`", anew(files))),
        Ok(Served::Nobody) => Finding::problem(
            "the system does not know that Bach is running, so screen sharing, file dialogs and background services may not work",
        )
        .fixed_by(anew(files)),
        Err(why) => Finding::not_checked(told!("which desktop session the system works for: {why}")),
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
            "helpers that started outside this session of Bach still run ({}), so screen sharing, file dialogs and dark mode may fail in Bach",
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
    let served = served(machine, bach);
    let mut findings = vec![systemd(files, &served)];
    findings.extend(target(machine, files));
    if !matches!(served, Ok(Served::Another(_))) {
        findings.push(portals(machine, bach));
    }
    findings.extend(failed(machine));
    findings
}

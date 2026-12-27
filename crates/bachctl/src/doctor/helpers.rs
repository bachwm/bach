use std::path::Path;

use super::Finding;
use super::machine::{Machine, Package};

const NOTICES: &str = "org.freedesktop.Notifications";
const BUS: &str = "org.freedesktop.DBus";
const POLKIT: &str = "/usr/share/polkit-1";
const ASKERS: [&str; 3] = ["polkit", "policykit", "soteria"];
const SOUND: &str = "pipewire-pulse";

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
        Ok(true) => Finding::fine("a program shows notifications")
            .in_short("notifications"),
        Ok(false) => Finding::warning(
            "no program shows notifications, so you miss what apps tell you and the warnings about the battery",
        )
        .fixed_by("install one, such as mako, and start it with the line `autostart \"mako\"` in wm.kdl"),
        Err(why) => Finding::not_checked(told!("whether a program shows notifications: {why}")),
    }
}

fn passwords(machine: &Machine) -> Finding {
    let asks = |name: &str| ASKERS.iter().any(|one| name.contains(one));
    if machine.processes.iter().any(|one| asks(one.name())) {
        return Finding::fine(
            "a program asks for your password when an app needs the rights of an administrator",
        )
        .in_short("password prompts");
    }
    Finding::warning(
        "bachctl sees no program that asks for your password when an app needs the rights of an administrator, such as to install a package or to mount a disk; without one that just fails",
    )
    .fixed_by("install a so-called polkit agent, such as mate-polkit, and start it with an `autostart` line in wm.kdl")
}

fn sound(machine: &Machine) -> Finding {
    let runs = |one: &str| [SOUND, "pulseaudio"].contains(&one);
    if machine.processes.iter().any(|one| runs(one.name()))
        || machine.is_there(&machine.runtime().join("pulse/native"))
    {
        return Finding::fine("apps that play sound through PulseAudio, as most do, can")
            .in_short("sound");
    }
    let without = "many apps, such as browsers, may have no sound: they play it through PulseAudio, and nothing takes that";
    if machine.program(SOUND).is_some() {
        Finding::warning(told!("{without}; {SOUND} is installed but does not run"))
            .fixed_by(format!("systemctl --user enable --now {SOUND}.socket"))
    } else {
        Finding::warning(without).fixed_by(machine.installs(&Package::PipewirePulse))
    }
}

pub fn findings(machine: &Machine) -> Vec<Finding> {
    let mut findings = Vec::new();
    if machine.display().is_some() {
        findings.push(notices(machine));
        if machine.is_there(Path::new(POLKIT)) {
            findings.push(passwords(machine));
        }
    } else {
        findings.push(machine.without_bach("notifications and password prompts"));
    }
    findings.push(sound(machine));
    findings
}

use bach_config::power::Profile;
use bach_config::{PowerButton, Settings};

use super::Finding;
use super::machine::{Machine, Package, last_part};
use super::settings::{Files, program_of};

const BACH_POWER: &str = "bach-power";
const MENU: &str = "bach-logout";
const AUTOSTART: &str = "add the line `autostart \"bach-power\"` to wm.kdl";
const NO_LOGIND: &str = "logind does not answer";
const WHO_DECIDES: &str = "who decides about the lid and the power button";

fn word<'a>(told: &'a str, name: &str) -> &'a str {
    let mut lines = told.lines();
    let found = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(' '));
    found.unwrap_or_default()
}

fn sleep(told: &str) -> Finding {
    match word(told, "sleep") {
        "yes" => Finding::fine("the computer can sleep").in_short("sleep"),
        "no unsupported" => {
            Finding::warning("this computer cannot sleep: Linux finds no way to do it here")
                .fixed_by("look for a setting about sleep in the computer's own setup (BIOS)")
        }
        "no forbidden" => {
            Finding::warning("the computer cannot sleep: the system's settings forbid it").fixed_by(
                "`systemd-analyze cat-config systemd/sleep.conf` shows them; a rule of polkit can forbid it too",
            )
        }
        "no password" => Finding::warning(
            "the computer does not go to sleep by itself: the system asks for an administrator's password first",
        )
        .fixed_by(
            "end the other logins, which `loginctl` lists; when there is none, a rule of polkit asks for the password",
        ),
        _ => Finding::not_known("whether the computer can sleep", NO_LOGIND),
    }
}

fn parts(told: &str) -> Vec<Finding> {
    let (battery, lid) = (word(told, "battery"), word(told, "lid"));
    let lacks = match (battery, lid) {
        ("none", "none") => Some("this computer has no battery and no lid"),
        ("none", _) => Some("this computer has no battery"),
        (_, "none") => Some("this computer has no lid"),
        _ => None,
    };
    let charge = (battery != "none")
        .then(|| Finding::fine(told!("the battery is at {battery}%")).in_short("battery"));
    let lacks = lacks.map(|lacks| Finding::fine(lacks).in_short(lacks));
    charge.into_iter().chain(lacks).collect()
}

fn profile(machine: &Machine, files: &Files, told: &str) -> Option<Finding> {
    let offers = word(told, "profiles");
    let settings = files.power.values().filter(|power| power.manage);
    let written = settings.map_or([None; 2], |power| {
        [power.profile_on_battery, power.profile_on_the_charger]
    });
    let mut written = written.into_iter().flatten().map(Profile::word);
    let finding = match offers {
        "" => return None,
        "none" if written.next().is_some() => {
            let installs = machine.installs(&Package::PowerProfiles);
            Finding::warning("power.kdl sets a power profile, but no program here can switch it")
                .fixed_by(format!("{installs}, or start it if it is installed"))
        }
        "none" => {
            Finding::fine("no program here offers power profiles; `power-profiles-daemon` is one")
                .in_short("no power profiles")
        }
        _ => match written.find(|written| offers.split(' ').all(|one| one != *written)) {
            Some(lacks) => Finding::warning(told!(
                "power.kdl sets the power profile {lacks}, which this computer does not have"
            ))
            .fixed_by(format!("write one of these: {offers}")),
            None => Finding::fine(told!("the power profile is {}", word(told, "profile")))
                .in_short("power profile"),
        },
    };
    Some(finding)
}

fn light(files: &Files, told: &str) -> Option<Finding> {
    let settings = files.power.values();
    let dims = settings.is_some_and(|power| power.manage && power.dims_to > 0);
    match word(told, "backlight") {
        "yes" => Some(
            Finding::fine("Linux finds a screen here that can be dimmed").in_short("brightness"),
        ),
        "none" if dims => Some(
            Finding::warning(
                "power.kdl dims the screen on battery, but Linux finds no brightness to change here",
            )
            .fixed_by("take the line `dim-on-battery-to` out of power.kdl"),
        ),
        _ => None,
    }
}

fn limit(machine: &Machine, files: &Files, told: &str) -> Option<Finding> {
    let power = files.power.values().filter(|power| power.manage);
    let wanted = power.and_then(|power| power.charge_limit);
    let to = match word(told, "limit-at") {
        "" | "none" => "in part".to_string(),
        at => format!("to {at}%"),
    };
    let why = "end bach-power and start it in a terminal; it says why";
    let no_way = "the charge of this battery cannot be limited: UPower finds no way to do it here";
    let unknown =
        "UPower does not answer, so Bach cannot see or change how far the battery is charged";
    let finding = match (word(told, "limit"), wanted) {
        ("on", Some(false)) => Finding::warning(told!(
            "power.kdl wants the battery charged fully, but it is charged only {to}"
        ))
        .fixed_by(why),
        ("on", _) => {
            Finding::fine(told!("the battery is charged only {to}")).in_short("charging limit")
        }
        ("off", Some(true)) => Finding::warning(
            "power.kdl limits the charge of the battery, but it is still charged fully",
        )
        .fixed_by(why),
        ("off", _) => Finding::fine(told!(
            "the battery can be charged only {to}; `charge-limit yes` in power.kdl does that"
        ))
        .in_short("charging limit"),
        ("none", Some(true)) => {
            Finding::warning(no_way).fixed_by("take the line `charge-limit` out of power.kdl")
        }
        ("none", _) => Finding::fine(no_way).in_short("no charging limit"),
        ("no upower", Some(_)) => {
            Finding::warning(unknown).fixed_by(machine.installs(&Package::UPower))
        }
        ("no upower", None) => Finding::fine(unknown).in_short("charging limit unknown"),
        _ => return None,
    };
    Some(finding)
}

struct Handled {
    brief: &'static str,
    by_bach: &'static str,
    by_itself: Option<&'static str>,
    by_the_system: &'static str,
    not_by_bach: &'static str,
}

const LID: Handled = Handled {
    brief: "lid",
    by_bach: "closing the lid does what config.kdl says",
    by_itself: None,
    by_the_system: "the system decides what closing the lid does, on most laptops sleep, and nothing while another monitor is plugged in; `lid-closed-on-battery` in config.kdl lets Bach decide",
    not_by_bach: "config.kdl says what closing the lid does, but the system still decides that",
};
const BUTTON: Handled = Handled {
    brief: "power button",
    by_bach: "the power button does what config.kdl says",
    by_itself: Some(
        "the power button opens the menu to lock, log out, sleep, restart or shut down",
    ),
    by_the_system: "the system decides what the power button does; `power-button` in config.kdl lets Bach decide",
    not_by_bach: "config.kdl says what the power button does, but the system still decides that",
};

impl Handled {
    fn finding(&self, is_set: bool, who: &str) -> Finding {
        let says = match (is_set, who) {
            (false, "bach") => self.by_itself.unwrap_or(self.by_the_system),
            (false, _) => self.by_the_system,
            (true, "bach") => self.by_bach,
            (true, _) => {
                return Finding::problem(self.not_by_bach).fixed_by(
                    "leave Bach and start it again; its log says why the system did not leave it to Bach",
                );
            }
        };
        Finding::fine(says).in_short(self.brief)
    }
}

fn handled(machine: &Machine, settings: &Settings, told: &str) -> Vec<Finding> {
    if machine.status().is_none() {
        return vec![machine.without_bach(WHO_DECIDES)];
    }
    let (lid, button) = (word(told, "lid"), word(told, "button"));
    if button == "unknown" {
        return vec![Finding::not_known(WHO_DECIDES, NO_LOGIND)];
    }
    let mut findings = Vec::new();
    if lid != "none" {
        let on = [
            settings.lid_closed_on_battery,
            settings.lid_closed_on_charger,
            settings.lid_closed_with_monitors,
        ];
        findings.push(LID.finding(on.iter().any(Option::is_some), lid));
    }
    findings.push(BUTTON.finding(settings.power_button.is_some(), button));
    findings
}

fn menu(machine: &Machine, settings: &Settings, told: &str) -> Option<Finding> {
    let asks = match settings.power_button {
        None => word(told, "button") == "bach",
        Some(does) => does == PowerButton::Ask,
    };
    (asks && machine.program(MENU).is_none()).then(|| {
        Finding::problem(
            "the power button opens a menu, but its program, bach-logout, is not installed",
        )
        .fixed_by(machine.mends("cargo build --release -p bach-logout, and put it in PATH"))
    })
}

fn watches(machine: &Machine, files: &Files, has_a_battery: bool) -> Option<Finding> {
    let settings = files.power.values();
    if settings.is_some_and(|power| !power.manage) {
        return Some(
            Finding::fine(
                "power.kdl says `manage no`, so Bach leaves the battery and an unused computer to other programs",
            )
            .in_short("`manage no`"),
        );
    }
    if machine.processes.iter().any(|one| one.name() == BACH_POWER) {
        return Some(
            Finding::fine("bach-power runs, and does what power.kdl says").in_short(BACH_POWER),
        );
    }
    let home = machine.home();
    let is_started = files
        .started_with_bach()
        .iter()
        .filter_map(|command| program_of(command, &home))
        .any(|program| last_part(&program) == BACH_POWER);
    if is_started {
        return machine.status().map(|_| {
            Finding::warning("wm.kdl starts bach-power, but it does not run")
                .fixed_by("start `bach-power` in a terminal; it says why it ends")
        });
    }
    if has_a_battery {
        return Some(
            Finding::warning(
                "nothing warns you when the battery runs low, and nothing puts an unused laptop to sleep, since bach-power does not run",
            )
            .fixed_by(format!(
                "{AUTOSTART}; if another program does that, write `manage no` in power.kdl"
            )),
        );
    }
    settings.map(|_| {
        Finding::warning("power.kdl changes nothing, since nothing starts bach-power")
            .fixed_by(AUTOSTART)
    })
}

pub fn findings(machine: &Machine, files: &Files) -> Vec<Finding> {
    let told = machine.asks(BACH_POWER, &["works"]);
    let mut findings = match &told {
        Ok(told) => vec![sleep(told)],
        Err(why) => vec![Finding::not_known("whether the computer can sleep", why)],
    };
    let told = told.unwrap_or_default();
    let settings = files.settings();
    if !told.is_empty() {
        findings.extend(parts(&told));
        findings.extend(profile(machine, files, &told));
        findings.extend(light(files, &told));
        if word(&told, "battery") != "none" {
            findings.extend(limit(machine, files, &told));
        }
        findings.extend((settings.iter()).flat_map(|settings| handled(machine, settings, &told)));
    }
    findings.extend(settings.and_then(|settings| menu(machine, &settings, &told)));
    let has_a_battery = !["", "none"].contains(&word(&told, "battery"));
    findings.extend(watches(machine, files, has_a_battery));
    findings
}

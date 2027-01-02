use std::path::{Path, PathBuf};

use super::machine::{Machine, Package};
use super::session::{STARTS_ANEW, Served};
use super::theme::value_in;
use super::{Finding, Verdict, Words, session};
use crate::choosing;

const SEE_SESSION: &str = "the part \"Session\" below says how";
const SERVICES: &str = "dbus-1/services";
const PORTAL: &str = "org.freedesktop.portal.Desktop.service";
const WLR: &str = "org.freedesktop.impl.portal.desktop.wlr.service";
const PORTALS: &str = "xdg-desktop-portal";
const NEW_CAPTURE: &[u8] = b"ext_image_copy_capture_manager_v1";
const OLD_CAPTURE: &[u8] = b"zwlr_screencopy_manager_v1";
const SCREEN_CAST: &str = "org.freedesktop.impl.portal.ScreenCast";
const OF_WLR: &str = "xdg-desktop-portal-wlr";
const PICKERS: [&str; 5] = ["slurp", "wmenu", "wofi", "rofi", "bemenu"];
const SCREENS: u32 = 1;
const WINDOWS: u32 = 2;
const OURS: &str = "bachctl";

fn in_data(machine: &Machine, name: &str) -> Option<PathBuf> {
    machine
        .data_folders()
        .into_iter()
        .map(|folder| folder.join(name))
        .find(|path| machine.is_there(path))
}

fn missing(machine: &Machine, says: impl Into<Words>, package: &Package) -> Finding {
    Finding::problem(says).fixed_by(machine.installs(package))
}

fn pipewire(machine: &Machine) -> Finding {
    let runs = |name: &str| machine.processes.iter().any(|one| one.name() == name);
    if runs("pipewire") {
        if runs("wireplumber") || runs("pipewire-media-session") {
            return Finding::fine("PipeWire and its session manager run").in_short("PipeWire");
        }
        let without = "PipeWire runs without its session manager WirePlumber, so screens cannot be shared and there may be no sound";
        return match machine.program("wireplumber") {
            Some(_) => {
                Finding::problem(without).fixed_by("systemctl --user enable --now wireplumber")
            }
            None => missing(machine, without, &Package::Wireplumber),
        };
    }
    if machine.program("pipewire").is_none() {
        return missing(
            machine,
            "PipeWire is not installed, and screens are shared through it",
            &Package::Pipewire,
        );
    }
    if machine.program("wireplumber").is_none() {
        return missing(
            machine,
            "PipeWire's session manager WirePlumber is not installed",
            &Package::Wireplumber,
        );
    }
    if machine.is_there(&machine.runtime().join("pipewire-0")) {
        return Finding::fine("PipeWire starts when an app needs it").in_short("PipeWire");
    }
    Finding::problem("PipeWire is installed but does not run")
        .fixed_by("systemctl --user enable --now pipewire.socket wireplumber")
}

fn wlr(machine: &Machine) -> Finding {
    let known = in_data(machine, &format!("{PORTALS}/portals/wlr.portal"));
    if known.is_none() {
        return missing(
            machine,
            "the part of the portal that shares Bach's screens is missing (xdg-desktop-portal-wlr)",
            &Package::PortalWlr,
        );
    }
    let program = in_data(machine, &format!("{SERVICES}/{WLR}"))
        .and_then(|path| machine.text(&path))
        .and_then(|text| {
            let line = text.lines().find_map(|line| line.strip_prefix("Exec="))?;
            line.split_whitespace().next().map(PathBuf::from)
        });
    let unclear = |why: &str| {
        Finding::not_checked(told!(
            "whether xdg-desktop-portal-wlr is new enough for Bach (0.8 or later): {why}"
        ))
    };
    let Some(program) = program else {
        return unclear("its service file does not tell which program it is");
    };
    if !machine.is_there(&program) {
        return missing(
            machine,
            told!(
                "xdg-desktop-portal-wlr cannot start: its program {} is not there",
                program.display()
            ),
            &Package::PortalWlr,
        );
    }
    let bytes = match machine.read(&program) {
        Ok(bytes) => bytes.unwrap_or_default(),
        Err(why) => return unclear(&why),
    };
    let names = |what: &[u8]| bytes.windows(what.len()).any(|part| part == what);
    if names(NEW_CAPTURE) {
        return Finding::fine("xdg-desktop-portal-wlr is installed").in_short("the portal");
    }
    if names(OLD_CAPTURE) {
        return Finding::problem(
            "xdg-desktop-portal-wlr is too old: Bach needs 0.8 or later to share screens",
        )
        .fixed_by(format!(
            "update it: {}",
            machine.installs(&Package::PortalWlr)
        ));
    }
    unclear("its program does not say how it captures")
}

fn chosen_file(machine: &Machine) -> Option<(PathBuf, String)> {
    let mut folders = machine.config_folders();
    folders.push(PathBuf::from("/etc"));
    folders.extend(machine.data_folders());
    folders.push(PathBuf::from("/usr/share"));
    folders
        .into_iter()
        .flat_map(|folder| {
            ["bach-portals.conf", "portals.conf"].map(|name| folder.join(PORTALS).join(name))
        })
        .find_map(|path| machine.text(&path).map(|text| (path, text)))
}

pub fn serves(text: &str, interface: &str) -> Option<String> {
    let mut preferred = false;
    let mut usual = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            preferred = line == "[preferred]";
        } else if let Some((name, value)) = line.split_once('=').filter(|_| preferred) {
            let value = value.trim().to_string();
            match name.trim() {
                name if name == interface => return Some(value),
                "default" => usual = Some(value),
                _ => {}
            }
        }
    }
    usual
}

fn shares_screens(machine: &Machine, name: &str) -> bool {
    in_data(machine, &format!("{PORTALS}/portals/{name}.portal"))
        .and_then(|path| machine.text(&path))
        .and_then(|text| value_in(&text, "portal", "Interfaces"))
        .is_some_and(|all| all.split(';').any(|one| one.trim() == SCREEN_CAST))
}

fn portals_file(machine: &Machine) -> Finding {
    let ours = machine.data_home().join(PORTALS).join("bach-portals.conf");
    let copy = machine.mends(&format!(
        "install -Dm644 share/{PORTALS}/bach-portals.conf {}",
        ours.display()
    ));
    let Some((path, text)) = chosen_file(machine) else {
        return Finding::problem("the file that tells the portal how to share screens in Bach is missing (bach-portals.conf)")
            .fixed_by(copy);
    };
    let served = serves(&text, SCREEN_CAST).unwrap_or_default();
    let chosen = served
        .split(';')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .find(|name| ["wlr", "*", "none"].contains(name) || shares_screens(machine, name));
    match chosen {
        Some("wlr") => {
            return Finding::fine(told!(
                "{} has the portal share Bach's screens",
                path.display()
            ))
            .in_short("its settings");
        }
        Some("*") => {
            return Finding::not_checked(told!(
                "who shares Bach's screens: {} leaves it to the portal",
                path.display()
            ));
        }
        _ => {}
    }
    let finding = Finding::problem(told!(
        "{} does not have `wlr` share screens, so sharing fails in Bach",
        path.display()
    ));
    if path.ends_with(Path::new("bach-portals.conf")) {
        finding.fixed_by(format!(
            "add the line `{SCREEN_CAST}=wlr` under `[preferred]`"
        ))
    } else {
        let own = machine
            .config_home()
            .join(PORTALS)
            .join("bach-portals.conf");
        let copy = format!("{PORTALS}/bach-portals.conf {}", own.display());
        finding.fixed_by(if machine.is_packaged() {
            format!("install -Dm644 /usr/share/{copy}")
        } else {
            format!("in Bach's source folder: install -Dm644 share/{copy}")
        })
    }
}

enum Picker {
    Ours(String, PathBuf),
    Other(PathBuf),
    Unsaid(PathBuf),
}

fn bachctl_in(command: &str) -> Option<String> {
    let program = command.trim().strip_suffix("choose")?;
    let program = program.strip_suffix(char::is_whitespace)?.trim();
    let quoted = program
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''));
    let program = quoted.map_or_else(|| program.to_string(), |inner| inner.replace(r"'\''", "'"));
    let ours = Path::new(&program).file_name()? == OURS;
    ours.then_some(program)
}

fn own_picker(machine: &Machine) -> Option<Picker> {
    let path = machine
        .config_folders()
        .into_iter()
        .flat_map(|folder| ["Bach", "config"].map(|name| folder.join(OF_WLR).join(name)))
        .find(|path| machine.is_there(path))?;
    let text = machine.text(&path)?;
    let kind = value_in(&text, "screencast", "chooser_type");
    let command = value_in(&text, "screencast", "chooser_cmd");
    if kind.is_none() && command.is_none() {
        return Some(Picker::Unsaid(path));
    }
    let ours = command.as_deref().and_then(bachctl_in);
    Some(match ours.filter(|_| kind.as_deref() == Some("dmenu")) {
        Some(program) => Picker::Ours(program, path),
        None => Picker::Other(path),
    })
}

fn of_bachctl(machine: &Machine, program: &str, file: &Path) -> Finding {
    if machine.program(program).is_none() {
        return Finding::problem(told!(
            "nothing can be shared: the portal is to let you pick with {program}, which is not there"
        ))
        .fixed_by(format!(
            "with bachctl in PATH, change one line in {}: chooser_cmd=bachctl choose",
            file.display()
        ));
    }
    let list = choosing::lists().find(|name| machine.program(name).is_some());
    match (machine.program(choosing::POINTING), list) {
        (Some(_), Some(list)) => Finding::fine(told!(
            "you pick a screen or a window to share with the mouse, and windows out of sight from a list in {list}"
        )).in_short("picking with the mouse"),
        (Some(_), None) => Finding::warning(
            "no program shows a list, so windows out of sight cannot be shared, and apps that offer screens and windows together, such as OBS, can share nothing",
        )
        .fixed_by(format!(
            "install one of {}",
            choosing::lists().collect::<Vec<_>>().join(", ")
        )),
        (None, Some(list)) => Finding::warning(told!(
            "slurp is not installed, so you pick what to share from a list in {list} and not with the mouse"
        ))
        .fixed_by(machine.installs(&Package::Slurp)),
        (None, None) => Finding::problem("nothing lets you pick what to share")
            .fixed_by(machine.installs(&Package::Slurp)),
    }
}

fn chooser_file(machine: &Machine, own: Option<&Path>) -> String {
    if let Some(path) = own {
        return format!(
            "with bachctl in PATH, add under [screencast] in {}: chooser_type=dmenu and chooser_cmd=bachctl choose",
            path.display()
        );
    }
    let own = machine.config_home().join(OF_WLR).join("Bach");
    let copy = format!("install -Dm644 share/{OF_WLR}/Bach {}", own.display());
    if machine.is_packaged() {
        machine.mends(&copy)
    } else {
        format!("with bachctl in PATH, {}", machine.mends(&copy))
    }
}

fn picker(machine: &Machine) -> Finding {
    let own = match own_picker(machine) {
        Some(Picker::Ours(program, file)) => return of_bachctl(machine, &program, &file),
        Some(Picker::Other(path)) => {
            return Finding::not_checked(told!(
                "how you pick the screen to share: {} has its own way",
                path.display()
            ));
        }
        Some(Picker::Unsaid(path)) => Some(path),
        None => None,
    };
    let found = PICKERS
        .into_iter()
        .find(|name| machine.program(name).is_some());
    match found {
        Some("slurp") => {
            Finding::warning("slurp lets you pick a screen with the mouse, but not a window")
                .fixed_by(chooser_file(machine, own.as_deref()))
        }
        Some(other) => Finding::warning(told!(
            "slurp is not installed, so you pick a shared screen from a list in {other} and not with the mouse"
        ))
        .fixed_by(machine.installs(&Package::Slurp)),
        None => Finding::warning("nothing lets you pick which screen to share")
            .fixed_by(machine.installs(&Package::Slurp)),
    }
}

fn offered(machine: &Machine, bach: &str) -> Finding {
    match session::served(machine, bach) {
        Ok(Served::Bach) => {}
        Ok(Served::Another(other)) => {
            return Finding::problem(told!(
                "apps may not be able to share what you see in Bach: another desktop session of yours is still open ({other}), and it may get their requests"
            ))
            .fixed_by(SEE_SESSION);
        }
        Ok(Served::Misnamed | Served::Nobody) => {
            return Finding::not_checked(
                "whether apps can share now: the system does not know that this session is Bach's",
            )
            .fixed_by(SEE_SESSION);
        }
        Err(why) => return Finding::not_checked(told!("whether apps can share now: {why}")),
    }
    let asked = machine.runs_to_its_end(
        "busctl",
        &[
            "--user",
            "get-property",
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.ScreenCast",
            "AvailableSourceTypes",
        ],
    );
    let kinds = match asked {
        Ok((Some(0), said)) => {
            let kinds = said.trim().strip_prefix("u ");
            match kinds.and_then(|kinds| kinds.parse::<u32>().ok()) {
                Some(kinds) => kinds,
                None => {
                    return Finding::not_checked(
                        "whether apps can share now: bachctl cannot read what the portal said",
                    );
                }
            }
        }
        Ok((Some(_), _)) => 0,
        Ok((None, _)) => {
            return Finding::not_checked("whether apps can share now: `busctl` was ended");
        }
        Err(why) => return Finding::not_checked(told!("whether apps can share now: {why}")),
    };
    let finding = match (kinds & SCREENS != 0, kinds & WINDOWS != 0) {
        (true, true) => {
            return Finding::fine("the portal offers apps your screens and windows to share")
                .in_short("it answers");
        }
        (true, false) => {
            Finding::warning("the portal offers apps your screens to share, but no single windows")
        }
        (false, _) => Finding::problem(
            "apps cannot share a screen now: the portal was asked and does not offer it",
        ),
    };
    finding.fixed_by(STARTS_ANEW)
}

pub fn findings(machine: &Machine) -> Vec<Finding> {
    let mut findings = vec![pipewire(machine)];
    if in_data(machine, &format!("{SERVICES}/{PORTAL}")).is_none() {
        findings.push(missing(
            machine,
            "the desktop portal is not installed: apps ask it for screen sharing, file dialogs and dark mode",
            &Package::Portal,
        ));
        return findings;
    }
    let parts = [wlr(machine), portals_file(machine)];
    let is_whole = parts.iter().all(|one| one.verdict != Verdict::Problem)
        && in_data(machine, &format!("{SERVICES}/{WLR}")).is_some();
    findings.extend(parts);
    if let Some(bach) = machine.display().filter(|_| is_whole) {
        findings.push(offered(machine, bach));
    }
    if in_data(machine, &format!("{PORTALS}/portals/gtk.portal")).is_none() {
        findings.push(
            Finding::warning("xdg-desktop-portal-gtk is not installed, so apps such as Chrome do not hear about dark mode and have no file dialogs")
                .fixed_by(machine.installs(&Package::PortalGtk)),
        );
    }
    findings.push(picker(machine));
    findings
}

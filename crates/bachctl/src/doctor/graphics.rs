use std::collections::BTreeSet;
use std::path::Path;

use bach_status::{About, Chosen};

use super::Finding;
use super::bach::troubles;
use super::machine::{Machine, Process, last_part};

const NODES: &str = "/dev/dri";
const DATA: &str = "user-data-dir=";
const PARTS_OF_AN_APP: [&str; 2] = ["type=utility", "type=renderer"];
const OF_ANOTHER: &str = " (another user)";
const SLOW_STRETCHES: u32 = 5;
const WITHOUT_THE_CARD: [&str; 4] = [
    "use-gl=disabled",
    "use-gl=swiftshader",
    "use-angle=swiftshader",
    "use-angle=swiftshader-webgl",
];

fn drawing(machine: &Machine) -> Vec<Finding> {
    let Some(status) = machine.status() else {
        return vec![machine.without_bach("how Bach draws")];
    };
    let Some(drawing) = &status.drawing else {
        return vec![Finding::not_checked("how Bach draws: it does not say")];
    };
    let parts = [About::Card, About::Drawing, About::Effects];
    let mut found = troubles(machine, |about| parts.contains(&about));
    let how = drawing.chosen.said();
    match &drawing.chosen {
        Chosen::Gpu(_) if found.is_empty() => {
            let draws = Finding::fine(told!("Bach draws with {how}"));
            found.push(draws.in_short(format!("Bach draws with {how}")));
        }
        Chosen::Gpu(_) | Chosen::CpuInstead(_) => {}
        Chosen::Cpu(_) => found.push(
            Finding::warning(told!(
                "Bach draws with {how}; that is slower, and there are no blurs and shadows"
            ))
            .fixed_by("start Bach without `--draw cpu` and `--safe-mode`, and look whether the card's driver (Mesa) is installed"),
        ),
    }
    found
}

fn carried(machine: &Machine) -> Vec<Finding> {
    let screens = machine
        .status()
        .into_iter()
        .flat_map(|status| &status.screens);
    let carried =
        screens.filter_map(|screen| Some((screen, screen.stages?, screen.other_card.as_ref()?)));
    carried
        .map(|(screen, stages, card)| {
            let monitor = format!("connector {} of {card}", screen.connector);
            if (1..SLOW_STRETCHES).contains(&stages.slow) {
                return Finding::fine(told!(
                    "another graphics card draws for the monitor on {monitor}; that was too slow in {} of {} stretches of 120 pictures, too few to say more",
                    stages.slow,
                    stages.stretches
                ));
            }
            if stages.slow == 0 {
                return Finding::fine(told!(
                    "another graphics card draws for the monitor on {monitor}, and that was not too slow"
                ));
            }
            let parts = [stages.drawn, stages.read, stages.waited, stages.carried];
            let took = parts.map(u64::from).iter().sum::<u64>() / 1000;
            let misses = if stages.ahead {
                "misses some refreshes"
            } else {
                "can run at half speed"
            };
            Finding::warning(told!(
                "the monitor on {monitor} {misses} when much of its picture changes, as in a full-screen video: another graphics card draws for it, and drawing its pictures and bringing them over took too long ({took} ms on average, slow in {} of {} stretches of 120 pictures)",
                stages.slow,
                stages.stretches
            ))
            .fixed_by(format!(
                "let its own card draw: put the line `drawing-card \"{card}\"` into ~/.config/bach/config.kdl, in place of another `drawing-card` line if there is one, log out and log in again. A laptop then uses more battery, also without that monitor"
            ))
        })
        .collect()
}

fn nodes(machine: &Machine) -> Finding {
    let mut nodes: Vec<String> = machine
        .names_in(Path::new(NODES))
        .into_iter()
        .filter(|name| name.starts_with("renderD"))
        .collect();
    nodes.sort();
    if nodes.is_empty() {
        return Finding::problem("no graphics card that can draw is there (/dev/dri/renderD*)")
            .fixed_by("look whether the card's driver is installed and loaded");
    }
    let open = nodes
        .iter()
        .any(|name| machine.may_open(&Path::new(NODES).join(name)));
    if open {
        Finding::fine("apps may use the graphics card").in_short("open to apps")
    } else {
        Finding::problem("you may not use the graphics card, so apps draw with the processor")
            .fixed_by("sudo usermod -aG render,video \"$USER\", then log in again")
    }
}

fn flags(process: &Process) -> Vec<&str> {
    match process.words.as_slice() {
        [title] => title.split(" --").skip(1).map(str::trim).collect(),
        words => words
            .iter()
            .map(|word| word.trim_start_matches("--"))
            .collect(),
    }
}

fn app(process: &Process, flags: &[&str]) -> String {
    let file = process
        .exe
        .as_ref()
        .and_then(|exe| exe.file_name()?.to_str())
        .unwrap_or_else(|| process.name());
    if process.exe.is_some() && !file.starts_with("electron") {
        return file.to_string();
    }
    data_of(flags).map_or(file, last_part).to_string()
}

fn data_of<'a>(flags: &[&'a str]) -> Option<&'a str> {
    flags
        .iter()
        .find_map(|flag| flag.strip_prefix(DATA))
        .map(|folder| folder.trim_end_matches('/'))
}

fn apps(machine: &Machine) -> Vec<Finding> {
    let mut quick = BTreeSet::new();
    let mut slow = BTreeSet::new();
    let mut told = BTreeSet::new();
    let own = machine.processes.iter().map(|one| (one, ""));
    let others = machine.of_others.iter().map(|one| (one, OF_ANOTHER));
    for (process, whose) in own.chain(others) {
        let flags = flags(process);
        if !flags.contains(&"type=gpu-process") {
            continue;
        }
        told.extend(data_of(&flags).filter(|_| whose.is_empty()));
        let name = format!("{}{whose}", app(process, &flags));
        if flags.iter().any(|flag| WITHOUT_THE_CARD.contains(flag)) {
            slow.insert(name);
        } else {
            quick.insert(name);
        }
    }
    let silent: BTreeSet<&str> = machine
        .processes
        .iter()
        .filter(|process| process.exe.is_none())
        .filter_map(|process| {
            let flags = flags(process);
            let part = flags.iter().any(|flag| PARTS_OF_AN_APP.contains(flag));
            data_of(&flags).filter(|folder| part && !told.contains(folder))
        })
        .collect();
    let silent: BTreeSet<String> = silent
        .iter()
        .map(|folder| {
            let name = last_part(folder);
            let alike = silent
                .iter()
                .filter(|other| last_part(other) == name)
                .count();
            if alike > 1 || quick.contains(name) || slow.contains(name) {
                folder.to_string()
            } else {
                name.to_string()
            }
        })
        .collect();
    let named = |names: BTreeSet<String>| names.into_iter().collect::<Vec<_>>().join(", ");
    let mut findings = Vec::new();
    if quick.is_empty() && slow.is_empty() && silent.is_empty() {
        findings.push(Finding::fine("no Chrome or Electron app runs now"));
    }
    if !slow.is_empty() {
        findings.push(
            Finding::warning(told!(
                "these apps draw without the graphics card, which costs a lot of processor time: {}",
                named(slow)
            ))
            .fixed_by("turn hardware acceleration on in the app's settings and start it again; in Claude's app it is under Help, Troubleshooting"),
        );
    }
    if !quick.is_empty() {
        let names = named(quick);
        findings.push(
            Finding::fine(told!(
                "these Chrome and Electron apps use the graphics card: {names}"
            ))
            .in_short(names),
        );
    }
    if !silent.is_empty() {
        findings.push(Finding::not_checked(told!(
            "whether these apps use the graphics card, because they hide it: {}",
            named(silent)
        )));
    }
    findings
}

pub fn findings(machine: &Machine) -> Vec<Finding> {
    let mut findings = drawing(machine);
    findings.extend(carried(machine));
    findings.push(nodes(machine));
    findings.extend(apps(machine));
    findings
}

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bach_status::CARD_IS_LATE;

use super::bach::{Entry, newest_run, written};
use super::machine::Machine;

const OURS: [&str; 6] = [
    "bach-wm",
    "bach-wm-autoname",
    "bach-power",
    "bach-xwayland-satellite",
    "xwayland-satellite",
    "Xwayland",
];
const HOUR: u64 = 60 * 60 * 1_000;
const MEGABYTE: f64 = 1e6;
const NOT_KNOWN: &str = "not known";

type Fields = BTreeMap<String, String>;

struct Moment {
    computer: Option<(u64, u64)>,
    spent: BTreeMap<u32, u64>,
    card: BTreeMap<String, Fields>,
}

impl Moment {
    fn of(machine: &Machine, bach: u32, programs: &[(u32, &str)]) -> Moment {
        let spent = |pid: u32| Some((pid, spent(&machine.text(&of(pid, "stat"))?)?));
        let stat = machine.text(Path::new("/proc/stat"));
        Moment {
            computer: stat.as_deref().and_then(busy_and_all),
            spent: programs.iter().filter_map(|(pid, _)| spent(*pid)).collect(),
            card: on_the_card(machine, bach),
        }
    }
}

fn of(pid: u32, file: &str) -> PathBuf {
    PathBuf::from(format!("/proc/{pid}/{file}"))
}

fn first_number(text: &str) -> Option<u64> {
    text.split_whitespace().next()?.parse().ok()
}

fn fields(text: &str) -> Fields {
    let pairs = text.lines().filter_map(|line| line.split_once(':'));
    pairs
        .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
        .collect()
}

fn spent(stat: &str) -> Option<u64> {
    let (_, after) = stat.rsplit_once(')')?;
    let mut times = after.split_whitespace().skip(11).map(str::parse::<u64>);
    let (user, system) = (times.next()?.ok()?, times.next()?.ok()?);
    Some(user.saturating_add(system))
}

fn busy_and_all(stat: &str) -> Option<(u64, u64)> {
    let times = stat.lines().next()?.strip_prefix("cpu ")?;
    let times: Vec<u64> = times
        .split_whitespace()
        .take(8)
        .filter_map(|time| time.parse().ok())
        .collect();
    let all = times.iter().sum::<u64>();
    let idle = times.iter().skip(3).take(2).sum::<u64>();
    Some((all.saturating_sub(idle), all))
}

fn on_the_card(machine: &Machine, bach: u32) -> BTreeMap<String, Fields> {
    let folder = of(bach, "fdinfo");
    let files = machine.names_in(&folder).into_iter();
    let told = files.filter_map(|name| {
        let told = fields(&machine.text(&folder.join(name))?);
        let client = told.get("drm-client-id")?;
        let card = told.get("drm-pdev").map_or("", String::as_str);
        Some((format!("{card} {client}"), told))
    });
    told.collect()
}

fn percent(part: f64, whole: f64) -> f64 {
    if whole > 0.0 {
        100.0 * part / whole
    } else {
        0.0
    }
}

fn grown(before: &Fields, after: &Fields, name: &str) -> Option<f64> {
    let (old, new) = (before.get(name)?, after.get(name)?);
    Some(first_number(new)?.saturating_sub(first_number(old)?) as f64)
}

fn joined(told: BTreeMap<String, f64>, unit: &str) -> String {
    let told: Vec<String> = told
        .into_iter()
        .map(|(name, value)| format!("{name} {value:.1} {unit}"))
        .collect();
    match told.is_empty() {
        true => format!("{NOT_KNOWN}, the driver does not tell it"),
        false => told.join(", "),
    }
}

fn engines(before: &Moment, after: &Moment, passed: Duration) -> BTreeMap<String, f64> {
    let mut used = BTreeMap::new();
    for (client, now) in &after.card {
        let Some(old) = before.card.get(client) else {
            continue;
        };
        let driver = now.get("drm-driver").map_or("", String::as_str);
        for name in now.keys() {
            let share = if let Some(engine) = name.strip_prefix("drm-cycles-") {
                let all = grown(old, now, &format!("drm-total-cycles-{engine}"));
                grown(old, now, name)
                    .zip(all)
                    .map(|(own, all)| (engine, percent(own, all)))
            } else if let Some(engine) = name
                .strip_prefix("drm-engine-")
                .filter(|engine| !engine.starts_with("capacity-"))
            {
                let all = passed.as_nanos() as f64;
                grown(old, now, name).map(|own| (engine, percent(own, all)))
            } else {
                None
            };
            if let Some((engine, share)) = share {
                *used.entry(format!("{driver} {engine}")).or_default() += share;
            }
        }
    }
    used
}

fn bytes(size: &str) -> Option<f64> {
    let unit = match size.split_whitespace().nth(1) {
        None => 1.0,
        Some("KiB") => 1024.0,
        Some("MiB") => 1024.0 * 1024.0,
        Some("GiB") => 1024.0 * 1024.0 * 1024.0,
        Some(_) => return None,
    };
    Some(first_number(size)? as f64 * unit)
}

fn card_memory(after: &Moment) -> BTreeMap<String, f64> {
    let mut held = BTreeMap::new();
    for told in after.card.values() {
        let driver = told.get("drm-driver").map_or("", String::as_str);
        for (name, size) in told {
            if let Some(region) = name.strip_prefix("drm-resident-")
                && let Some(size) = bytes(size)
            {
                *held.entry(format!("{driver} {region}")).or_default() += size / MEGABYTE;
            }
        }
    }
    held
}

fn kilobytes(told: &Fields, names: &[&str]) -> Option<f64> {
    let sizes = names.iter().map(|name| first_number(told.get(*name)?));
    let sizes: Option<Vec<u64>> = sizes.collect();
    Some(sizes?.iter().sum::<u64>() as f64 * 1024.0 / MEGABYTE)
}

fn told(value: Option<f64>, unit: &str) -> String {
    value.map_or_else(
        || NOT_KNOWN.to_string(),
        |value| format!("{value:.1} {unit}"),
    )
}

fn memory(machine: &Machine, pid: u32) -> String {
    let read = |file: &str| fields(&machine.text(&of(pid, file)).unwrap_or_default());
    let own = kilobytes(&read("smaps_rollup"), &["Private_Clean", "Private_Dirty"]);
    let all = kilobytes(&read("status"), &["VmRSS"]);
    format!(
        "memory {} of its own, {} with what it shares",
        told(own, "MB"),
        told(all, "MB")
    )
}

fn computer(machine: &Machine, before: &Moment, after: &Moment) -> String {
    let busy = before.computer.zip(after.computer).map(|(old, new)| {
        let grown = |new: u64, old: u64| new.saturating_sub(old) as f64;
        percent(grown(new.0, old.0), grown(new.1, old.1))
    });
    let stat = machine.text(Path::new("/proc/stat")).unwrap_or_default();
    let is_core = |line: &&str| {
        let number = line.strip_prefix("cpu");
        number.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    let cores = stat.lines().filter(is_core).count();
    let memory = machine.text(Path::new("/proc/meminfo")).unwrap_or_default();
    let free = kilobytes(&fields(&memory), &["MemAvailable"]);
    format!(
        "whole computer: {} of all {cores} cores, {} of memory available",
        told(busy, "%"),
        told(free, "MB")
    )
}

fn effects(machine: &Machine) -> String {
    let text = written(machine);
    let run = newest_run(&text);
    let last = run.last().map_or(0, |entry| entry.ms);
    let is_late = |entry: &&Entry<'_>| {
        last.saturating_sub(entry.ms) <= HOUR && entry.text.starts_with(CARD_IS_LATE)
    };
    let times = run.iter().filter(is_late).count();
    format!("effects left out because frames came late: {times} times in the last hour of the log")
}

pub fn measured(machine: &Machine, waits: impl FnOnce() -> Duration) -> String {
    let Some(seen) = machine.seen() else {
        return "no running Bach was found, so nothing was measured\n".to_string();
    };
    let mut programs = vec![(seen.pid, "Bach")];
    for process in &machine.processes {
        let name = OURS.into_iter().find(|name| *name == process.name());
        if let Some(name) = name.filter(|_| machine.is_of(seen, process)) {
            programs.push((process.pid, name));
        }
    }
    let before = Moment::of(machine, seen.pid, &programs);
    let passed = waits();
    let after = Moment::of(machine, seen.pid, &programs);
    let seconds = passed.as_secs_f64();
    let mut text = format!("measured for {seconds:.1} s\n");
    let ticks = rustix::param::clock_ticks_per_second() as f64;
    for (pid, name) in programs {
        let spent = before.spent.get(&pid).zip(after.spent.get(&pid));
        let share =
            spent.map(|(old, new)| percent(new.saturating_sub(*old) as f64 / ticks, seconds));
        let _ = writeln!(
            text,
            "{name}: {} of one core, {}",
            told(share, "%"),
            memory(machine, pid)
        );
    }
    let used = joined(engines(&before, &after, passed), "%");
    let held = joined(card_memory(&after), "MB");
    let _ = writeln!(text, "graphics card, used by Bach: {used}");
    let _ = writeln!(text, "graphics memory, held by Bach: {held}");
    let _ = writeln!(text, "{}", computer(machine, &before, &after));
    let _ = writeln!(text, "{}", effects(machine));
    text
}

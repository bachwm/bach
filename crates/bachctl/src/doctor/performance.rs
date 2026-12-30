use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use bach_status::{CARD_IS_LATE, Status};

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
const NANOSECONDS: f64 = 1e9;
const NOT_KNOWN: &str = "not known";

type Fields = BTreeMap<String, String>;

struct Moment {
    at: Option<f64>,
    computer: Option<(u64, u64)>,
    spent: BTreeMap<u32, u64>,
    card: BTreeMap<String, Fields>,
}

impl Moment {
    fn of(machine: &Machine, bach: u32, programs: &[(u32, &str)]) -> Moment {
        let read = |path: &str| machine.text(Path::new(path));
        let spent = |pid: u32| Some((pid, spent(&machine.text(&of(pid, "stat"))?)?));
        Moment {
            at: read("/proc/uptime").and_then(|text| text.split(' ').next()?.parse().ok()),
            computer: read("/proc/stat").as_deref().and_then(busy_and_all),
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

fn percent(part: f64, whole: f64) -> Option<f64> {
    (whole > 0.0).then(|| 100.0 * part / whole)
}

fn share(old: &Fields, now: &Fields, engine: &str, passed: f64) -> Option<f64> {
    let number =
        |told: &Fields, what: &str| first_number(told.get(&format!("drm-{what}-{engine}"))?);
    let grown = |what: &str| Some(number(now, what)?.saturating_sub(number(old, what)?) as f64);
    let alike = number(now, "engine-capacity").unwrap_or(1) as f64;
    match grown("engine") {
        Some(busy) => percent(busy / NANOSECONDS, passed * alike),
        None => percent(grown("cycles")?, grown("total-cycles")? * alike),
    }
}

fn added_up(
    card: &BTreeMap<String, Fields>,
    keys: [&str; 2],
    value: impl Fn(&str, &Fields, &str) -> Option<f64>,
) -> BTreeMap<String, f64> {
    let mut sums = BTreeMap::new();
    for (client, told) in card {
        let driver = told.get("drm-driver").map_or("", String::as_str);
        let names: BTreeSet<&str> = told
            .keys()
            .filter_map(|name| keys.iter().find_map(|key| name.strip_prefix(key)))
            .collect();
        for name in names {
            if let Some(value) = value(client, told, name) {
                *sums.entry(format!("{driver} {name}")).or_default() += value;
            }
        }
    }
    sums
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

fn megabytes(told: &Fields, names: &[&str]) -> Option<f64> {
    let size = |name: &&str| {
        let size = told.get(*name)?;
        let unit = match size.split_whitespace().nth(1) {
            None => 1.0,
            Some("kB" | "KiB") => 1024.0,
            Some("MiB") => 1024.0 * 1024.0,
            Some(_) => return None,
        };
        Some(first_number(size)? as f64 * unit / MEGABYTE)
    };
    names.iter().map(size).sum()
}

fn told(value: Option<f64>, unit: &str) -> String {
    value.map_or_else(
        || NOT_KNOWN.to_string(),
        |value| format!("{value:.1} {unit}"),
    )
}

fn memory(machine: &Machine, pid: u32) -> String {
    let rollup = machine.text(&of(pid, "smaps_rollup")).unwrap_or_default();
    let sizes = fields(&rollup);
    format!(
        "memory {} of its own, {} with what it shares",
        told(megabytes(&sizes, &["Private_Clean", "Private_Dirty"]), "MB"),
        told(megabytes(&sizes, &["Rss"]), "MB")
    )
}

fn computer(machine: &Machine, before: &Moment, after: &Moment) -> String {
    let busy = before.computer.zip(after.computer).and_then(|(old, new)| {
        let grown = |new: u64, old: u64| new.saturating_sub(old) as f64;
        percent(grown(new.0, old.0), grown(new.1, old.1))
    });
    let read = |path: &str| machine.text(Path::new(path)).unwrap_or_default();
    let stat = read("/proc/stat");
    let cores = stat
        .lines()
        .skip(1)
        .take_while(|line| line.starts_with("cpu"));
    let free = megabytes(&fields(&read("/proc/meminfo")), &["MemAvailable"]);
    format!(
        "whole computer: {}, {} of memory available",
        told(busy, &format!("% of all {} cores", cores.count())),
        told(free, "MB")
    )
}

fn times_effects_left(machine: &Machine) -> Option<usize> {
    let is_kept = |status: &Status| status.black_box.is_some();
    if machine.hidden().is_some() || !machine.status().is_none_or(is_kept) {
        return None;
    }
    let text = written(machine);
    let run = newest_run(&text);
    let last = run.last()?.ms;
    let is_late = |entry: &&Entry<'_>| {
        last.saturating_sub(entry.ms) <= HOUR && entry.text.starts_with(CARD_IS_LATE)
    };
    Some(run.iter().filter(is_late).count())
}

pub fn measured(machine: &Machine, waits: impl FnOnce()) -> String {
    let Some(seen) = machine.seen() else {
        return "no running Bach was found, so nothing was measured\n".to_string();
    };
    let mut programs = vec![(seen.pid, "Bach")];
    for process in &machine.processes {
        let name = OURS.into_iter().find(|name| *name == process.name());
        let is_ours = |_: &&str| machine.is_of(seen, process) || machine.is_below(seen, process);
        programs.extend(name.filter(is_ours).map(|name| (process.pid, name)));
    }
    let before = Moment::of(machine, seen.pid, &programs);
    waits();
    let after = Moment::of(machine, seen.pid, &programs);
    let passed = before.at.zip(after.at).map(|(old, new)| new - old);
    let mut text = format!("time measured: {}\n", told(passed, "s"));
    let passed = passed.unwrap_or_default();
    let ticks = rustix::param::clock_ticks_per_second() as f64;
    for (pid, name) in programs {
        let spent = before.spent.get(&pid).zip(after.spent.get(&pid));
        let share =
            spent.and_then(|(old, new)| percent(new.saturating_sub(*old) as f64 / ticks, passed));
        let share = told(share, "% of one core");
        let _ = writeln!(text, "{name}: {share}, {}", memory(machine, pid));
    }
    let engines = ["drm-engine-", "drm-cycles-"];
    let used = added_up(&after.card, engines, |client, now, engine| {
        let old = before.card.get(client)?;
        let is_engine = !engine.starts_with("capacity-");
        share(old, now, engine, passed).filter(|_| is_engine)
    });
    let regions = ["drm-resident-", "drm-memory-"];
    let held = added_up(&after.card, regions, |_, told, region| {
        let size = |key: &str| megabytes(told, &[&format!("{key}{region}")]);
        regions.into_iter().find_map(size)
    });
    let left_out = times_effects_left(machine).map_or(NOT_KNOWN.to_string(), |times| {
        format!("{times} times in the last hour of the log")
    });
    let _ = writeln!(
        text,
        "graphics card, used by Bach: {}
graphics memory, held by Bach: {}
{}
effects left out because frames came late: {left_out}",
        joined(used, "%"),
        joined(held, "MB"),
        computer(machine, &before, &after)
    );
    text
}

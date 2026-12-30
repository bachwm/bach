use std::path::PathBuf;

use bach_status::{About, Line, Status};

use super::machine::{Bach, Machine, Process, Seen};
use super::settings::{BACH_WM, Files};
use super::{Finding, Verdict};

const STOOD: &str = "stood still";
const START_ANEW: &str = "save your work, leave Bach and start it again";
const LONGEST_TEXT: usize = 200;

pub fn worst(line: &Line) -> Option<Verdict> {
    match line.about {
        About::WindowManager { in_safe_mode: true } => Some(Verdict::Problem),
        _ => line.is_degraded().then_some(Verdict::Warning),
    }
}

pub fn troubles(machine: &Machine, wanted: impl Fn(About) -> bool) -> Vec<Finding> {
    let lines = machine.status().map(Status::lines).unwrap_or_default();
    let wanted = lines.iter().filter(|line| wanted(line.about));
    let found =
        wanted.filter_map(|line| Some(Finding::of(worst(line)?, line.plain().trim().to_string())));
    found.collect()
}

pub fn findings(machine: &Machine, files: &Files) -> Vec<Finding> {
    let mut findings = match &machine.bach {
        Bach::Runs(seen) => running(machine, seen, files),
        Bach::RunsNot => vec![Finding::not_checked(
            "no Bach runs now, so what only a running one can tell is left out",
        )],
        Bach::Unclear(why) => vec![Finding::not_checked(why.clone())],
    };
    findings.push(match machine.hidden() {
        Some(why) => Finding::not_checked(told!("past errors: {why}")),
        None => written_down(machine),
    });
    findings
}

fn running(machine: &Machine, seen: &Seen, files: &Files) -> Vec<Finding> {
    let mut findings = Vec::new();
    match &seen.status {
        Err(why) => findings.push(
            Finding::problem(told!(
                "Bach runs as process {} and does not say how it stands",
                seen.pid
            ))
            .with(vec![why.clone()]),
        ),
        Ok(_) => {
            let here = |about| matches!(about, About::Rest | About::WindowManager { .. });
            let found = troubles(machine, here);
            if found.is_empty() {
                let reports = if troubles(machine, |_| true).is_empty() {
                    "reports no trouble"
                } else {
                    "answers; what troubles it stands in the groups below"
                };
                findings.push(
                    Finding::fine(told!("Bach runs as process {} and {reports}", seen.pid))
                        .in_short("runs"),
                );
            }
            findings.extend(found);
        }
    }
    findings.push(age(machine, seen, files));
    findings
}

pub fn builds(status: &Status) -> Option<String> {
    let (own, runs) = (bach_version::line(), &status.version);
    (*runs != own).then(|| format!("Bach runs as {runs}, and this bachctl is {own}"))
}

fn age(machine: &Machine, seen: &Seen, files: &Files) -> Finding {
    let differ = machine.status().and_then(builds);
    let bach = machine.processes.iter().find(|one| one.pid == seen.pid);
    if bach.is_some_and(|bach| bach.replaced) {
        return Finding::warning("Bach was updated since it started, and the old one still runs")
            .with(differ.into_iter().collect())
            .fixed_by(START_ANEW);
    }
    if let Some(builds) = differ {
        return Finding::warning("Bach and this bachctl are not from one build")
            .with(vec![builds])
            .fixed_by(START_ANEW);
    }
    if bach.is_none_or(|bach| bach.exe.is_none()) {
        return Finding::not_checked(
            "whether the running Bach is the installed one: its file is not told",
        );
    }
    let old = machine.processes.iter().find(|process| {
        process.name() == BACH_WM
            && process.words.len() == 1
            && process.replaced
            && machine.is_of(seen, process)
    });
    if let Some(old) = old {
        let folder = |process: &Process| Some(process.exe.as_ref()?.parent()?.to_path_buf());
        let kept = files.names_bach_wm_alone() && bach.and_then(folder) == folder(old);
        Finding::warning("bach-wm was updated since it started, and the old one still runs")
            .fixed_by(if kept {
                START_ANEW
            } else {
                "bachctl wm restart"
            })
    } else {
        Finding::fine("the Bach that runs is the installed one").in_short("up to date")
    }
}

pub struct Entry<'a> {
    pub ms: u64,
    pub kind: &'a str,
    pub text: &'a str,
}

pub fn entry(line: &str) -> Option<Entry<'_>> {
    let (body, _) = line.rsplit_once(" #")?;
    let mut parts = body.splitn(4, ' ');
    parts.next()?.parse::<u64>().ok()?;
    Some(Entry {
        ms: parts.next()?.parse().ok()?,
        kind: parts.next()?,
        text: parts.next().unwrap_or_default(),
    })
}

fn ago(ms: u64) -> String {
    match ms / 60_000 {
        0 => "less than a minute".to_string(),
        1 => "1 minute".to_string(),
        minutes if minutes < 120 => format!("{minutes} minutes"),
        minutes => format!("{} hours", minutes / 60),
    }
}

pub fn logs(machine: &Machine) -> PathBuf {
    machine.state_home().join("bach")
}

pub fn written(machine: &Machine) -> String {
    let folder = logs(machine);
    ["blackbox.old", "blackbox"]
        .into_iter()
        .filter_map(|name| machine.text(&folder.join(name)))
        .collect()
}

pub fn newest_run(text: &str) -> Vec<Entry<'_>> {
    let mut entries: Vec<Entry<'_>> = text.lines().filter_map(entry).collect();
    let begun = entries.iter().rposition(|entry| entry.kind == "start");
    entries.split_off(begun.unwrap_or(0))
}

fn written_down(machine: &Machine) -> Finding {
    let text = written(machine);
    let run = newest_run(&text);
    let Some(last) = run.last() else {
        return Finding::not_checked(told!(
            "past errors: Bach has written nothing into {} yet",
            logs(machine).display()
        ));
    };
    let which = match machine.bach {
        Bach::Runs(_) => "since Bach started",
        Bach::RunsNot | Bach::Unclear(_) => "in Bach's last run",
    };
    let of = |wanted: fn(&Entry<'_>) -> bool| run.iter().filter(move |entry| wanted(entry));
    let errors = of(|entry| matches!(entry.kind, "error" | "broken")).count();
    let stalls = of(|entry| entry.kind == "stall" && entry.text.contains(STOOD)).count();
    let latest = run.iter().rfind(|entry| match entry.kind {
        "error" | "broken" => true,
        "stall" => entry.text.contains(STOOD),
        _ => false,
    });
    let Some(latest) = latest else {
        return Finding::fine(told!("no errors and no standstills {which}")).in_short("no errors");
    };
    let what: String = latest.text.chars().take(LONGEST_TEXT).collect();
    Finding::warning(told!(
        "{errors} errors and {stalls} standstills were written down {which}"
    ))
    .with(vec![format!(
        "the latest, {} before the last entry: {what}",
        ago(last.ms.saturating_sub(latest.ms))
    )])
    .fixed_by(
        "nothing to do if all works; otherwise write to the developers with bachctl doctor report",
    )
}

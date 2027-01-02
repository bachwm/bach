macro_rules! told {
    ($plain:literal $($rest:tt)*) => {
        $crate::doctor::Words {
            shown: format!($plain $($rest)*),
            plain: $plain,
        }
    };
}

mod account;
mod bach;
mod checked;
mod commands;
mod console_keys;
mod consoles;
mod drawn;
mod graphics;
mod helpers;
mod keyboards;
mod lock;
mod login_screens;
mod machine;
mod pam;
mod performance;
mod power;
mod report;
mod session;
mod settings;
mod sharing;
mod sysrq;
#[cfg(test)]
mod tests;
mod theme;
mod units;
mod weaker;
mod x11;

use std::path::PathBuf;

use bach_status::Line;

pub use bach::builds;
use checked::Checked;
use machine::Machine;
pub use report::Written;
use settings::Files;

const COLUMN: usize = 13;
const LONGEST_LINE: usize = 400;
const LEFT_OUT: &str = "(left out, because it can hold a name)";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    Fine,
    NotChecked,
    Warning,
    Problem,
}

impl Verdict {
    fn word(self) -> &'static str {
        match self {
            Verdict::Fine => "ok",
            Verdict::NotChecked => "not checked",
            Verdict::Warning => "warning",
            Verdict::Problem => "problem",
        }
    }
}

pub struct Words {
    shown: String,
    plain: &'static str,
}

impl From<&'static str> for Words {
    fn from(plain: &'static str) -> Words {
        Words {
            shown: plain.to_string(),
            plain,
        }
    }
}

impl From<String> for Words {
    fn from(shown: String) -> Words {
        Words {
            shown,
            plain: LEFT_OUT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub verdict: Verdict,
    pub says: String,
    plain: &'static str,
    pub brief: Option<String>,
    pub more: Vec<String>,
    pub fix: Option<String>,
}

impl Finding {
    fn of(verdict: Verdict, says: impl Into<Words>) -> Finding {
        let Words { shown, plain } = says.into();
        Finding {
            verdict,
            says: shown,
            plain,
            brief: None,
            more: Vec::new(),
            fix: None,
        }
    }

    fn fine(says: impl Into<Words>) -> Finding {
        Finding::of(Verdict::Fine, says)
    }

    fn not_checked(says: impl Into<Words>) -> Finding {
        Finding::of(Verdict::NotChecked, says)
    }

    fn not_known(what: &'static str, why: &str) -> Finding {
        Finding::not_checked(Words {
            shown: format!("{what}: {why}"),
            plain: what,
        })
    }

    fn warning(says: impl Into<Words>) -> Finding {
        Finding::of(Verdict::Warning, says)
    }

    fn problem(says: impl Into<Words>) -> Finding {
        Finding::of(Verdict::Problem, says)
    }

    fn in_short(mut self, brief: impl Into<String>) -> Finding {
        self.brief = Some(brief.into());
        self
    }

    fn with(mut self, more: Vec<String>) -> Finding {
        self.more = more;
        self
    }

    fn fixed_by(mut self, fix: impl Into<String>) -> Finding {
        self.fix = Some(fix.into());
        self
    }
}

#[derive(Debug)]
struct Group {
    name: &'static str,
    findings: Vec<Finding>,
}

pub struct Report {
    groups: Vec<Group>,
}

impl Report {
    fn count(&self, verdict: Verdict) -> usize {
        self.groups
            .iter()
            .flat_map(|group| &group.findings)
            .filter(|finding| finding.verdict == verdict)
            .count()
    }

    fn counted(&self, verdict: Verdict) -> String {
        let count = self.count(verdict);
        let word = verdict.word();
        match verdict {
            Verdict::Warning | Verdict::Problem if count != 1 => format!("{count} {word}s"),
            _ => format!("{count} {word}"),
        }
    }

    pub fn has_problems(&self) -> bool {
        self.count(Verdict::Problem) > 0
    }

    pub fn text(&self) -> String {
        let mut text = self.groups_told();
        let counted = [Verdict::Problem, Verdict::Warning, Verdict::NotChecked]
            .map(|verdict| self.counted(verdict));
        text.push_str(&counted.join(", "));
        text.push('\n');
        text
    }

    fn without_names(&self) -> String {
        let mut text = String::new();
        for group in &self.groups {
            for finding in &group.findings {
                if finding.verdict != Verdict::Fine {
                    let word = finding.verdict.word();
                    text.push_str(&format!(
                        "{word:COLUMN$}{}: {}\n",
                        group.name, finding.plain
                    ));
                }
            }
        }
        text
    }

    fn groups_told(&self) -> String {
        let mut text = String::new();
        for group in &self.groups {
            text.push_str(group.name);
            text.push('\n');
            for finding in &group.findings {
                let word = finding.verdict.word();
                text.push_str(&format!("  {word:COLUMN$}{}\n", shown(&finding.says)));
                let more = finding.more.iter().map(|line| shown(line));
                let fix = finding.fix.iter().map(|fix| format!("fix: {}", clean(fix)));
                for line in more.chain(fix) {
                    text.push_str(&format!("  {:COLUMN$}{line}\n", ""));
                }
            }
            text.push('\n');
        }
        text
    }
}

pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

pub fn shown(text: &str) -> String {
    let mut shown: String = clean(text).chars().take(LONGEST_LINE).collect();
    if text.chars().nth(LONGEST_LINE).is_some() {
        shown.push_str(" [cut]");
    }
    shown
}

pub fn colour_of(line: &Line) -> Option<&'static str> {
    bach::worst(line).map(drawn::colour)
}

fn known(
    machine: &Machine,
    what: &'static str,
    look: &dyn Fn() -> Vec<Finding>,
    told: &dyn Fn() -> Vec<Finding>,
) -> Vec<Finding> {
    let Some(why) = machine.hidden() else {
        return look();
    };
    let mut findings = vec![Finding::not_known(what, &why)];
    findings.extend(told());
    findings
}

fn of_the_lock(machine: &Machine, settings: &Files) -> (&'static str, Vec<Finding>) {
    let findings = known(
        machine,
        "the lock's settings",
        &|| lock::findings(machine, settings),
        &|| lock::told_by_bach(machine),
    );
    ("Lock and idle", findings)
}

fn reported(groups: impl IntoIterator<Item = (&'static str, Vec<Finding>)>) -> Report {
    let groups = groups.into_iter();
    Report {
        groups: groups
            .map(|(name, findings)| Group { name, findings })
            .collect(),
    }
}

fn examined(machine: &Machine) -> Report {
    let settings = settings::read(machine);
    let known =
        |what: &'static str, look: &dyn Fn() -> Vec<Finding>, told: &dyn Fn() -> Vec<Finding>| {
            known(machine, what, look, told)
        };
    let (of_the_lock, mut lock) = of_the_lock(machine, &settings);
    lock.extend(lock::not_known(machine));
    let groups = [
        (
            "Settings files",
            known(
                "the settings files",
                &|| settings::findings(machine, &settings),
                &Vec::new,
            ),
        ),
        ("Bach itself", bach::findings(machine, &settings)),
        (
            "Screen sharing",
            known("screen sharing", &|| sharing::findings(machine), &Vec::new),
        ),
        (
            "Session",
            known(
                "which desktop session the system works for",
                &|| session::findings(machine, &settings),
                &|| session::of_the_portals(machine),
            ),
        ),
        (
            "Theme",
            known(
                "the theme",
                &|| theme::findings(machine, &settings),
                &Vec::new,
            ),
        ),
        (
            "Desktop helpers",
            known(
                "the helpers of the desktop",
                &|| helpers::findings(machine),
                &Vec::new,
            ),
        ),
        (of_the_lock, lock),
        (
            "Power",
            known(
                "sleep, the battery, the lid and the power button",
                &|| power::findings(machine, &settings),
                &Vec::new,
            ),
        ),
        ("Graphics", graphics::findings(machine)),
        (
            "X11 apps",
            known(
                "the programs for X11 apps",
                &|| x11::findings(machine),
                &|| x11::told_by_bach(machine),
            ),
        ),
    ];
    reported(groups)
}

fn lock_checked(machine: &Machine) -> Checked {
    let settings = settings::read(machine);
    let report = reported([of_the_lock(machine, &settings)]);
    Checked::of(report, lock::asked(machine))
}

pub fn run(given: Option<PathBuf>) -> Report {
    examined(&Machine::this_one(given))
}

pub fn reports(given: Option<PathBuf>, waits: impl FnOnce()) -> Written {
    Written::on(&Machine::this_one(given), waits)
}

pub fn checks_the_lock(given: Option<PathBuf>) -> Checked {
    lock_checked(&Machine::this_one(given))
}

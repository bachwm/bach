use crate::look::{BAD, BOLD, COMMAND, FAINT, GOOD, Look, OPEN, WARN};

use super::{Finding, Group, Report, Verdict, clean, shown};

const TITLE: &str = "Bach setup";
const NARROWEST: usize = 40;
const NAMES: usize = 16;

fn mark(verdict: Verdict) -> (&'static str, &'static str) {
    match verdict {
        Verdict::Fine => ("✓", GOOD),
        Verdict::NotChecked => ("?", OPEN),
        Verdict::Warning => ("!", WARN),
        Verdict::Problem => ("✗", BAD),
    }
}

pub fn colour(verdict: Verdict) -> &'static str {
    mark(verdict).1
}

impl Look {
    pub(super) fn wide_enough(&self) -> Look {
        Look {
            width: self.width.max(NARROWEST),
            ..*self
        }
    }

    pub(super) fn marked(&self, verdict: Verdict, text: &str) -> String {
        self.block(&format!("{} ", self.mark(verdict)), 2, text, None)
    }

    fn mark(&self, verdict: Verdict) -> String {
        let (mark, colour) = mark(verdict);
        self.paint(colour, mark)
    }

    fn finding(&self, finding: &Finding) -> String {
        let first = format!("    {} ", self.mark(finding.verdict));
        let mut text = self.block(&first, 6, &shown(&finding.says), None);
        for line in &finding.more {
            text.push_str(&self.block("      ", 6, &shown(line), Some(FAINT)));
        }
        if let Some(fix) = &finding.fix {
            text.push_str(&format!(
                "      {} {}\n",
                self.paint(FAINT, "fix:"),
                self.paint(COMMAND, &clean(fix))
            ));
        }
        text
    }

    fn group(&self, group: &Group, all: bool) -> String {
        let worst = group.findings.iter().map(|finding| finding.verdict).max();
        let mark = self.mark(worst.unwrap_or(Verdict::NotChecked));
        let name = group.name;
        let told: Vec<&Finding> = group
            .findings
            .iter()
            .filter(|finding| all || finding.verdict != Verdict::Fine)
            .collect();
        let briefs: Vec<&str> = group
            .findings
            .iter()
            .filter(|finding| !all && finding.verdict == Verdict::Fine)
            .map(|finding| finding.brief.as_deref().unwrap_or(&finding.says))
            .collect();
        let mut text = if briefs.is_empty() {
            format!("{mark} {}\n", self.paint(BOLD, name))
        } else {
            let gap = " ".repeat(NAMES.saturating_sub(name.chars().count()));
            let first = format!("{mark} {}{gap}", self.paint(BOLD, name));
            let briefs = shown(&briefs.join(" · "));
            self.block(&first, NAMES + 2, &briefs, Some(FAINT))
        };
        for finding in told {
            text.push_str(&self.finding(finding));
        }
        text
    }
}

impl Report {
    pub(super) fn groups_drawn(&self, look: &Look) -> String {
        let groups = self.groups.iter();
        groups
            .map(|group| format!("\n{}\n", look.group(group, true)))
            .collect()
    }

    pub fn drawn(&self, look: &Look, all: bool) -> String {
        let look = &look.wide_enough();
        let counted: Vec<(&str, String)> = [
            Verdict::Fine,
            Verdict::Problem,
            Verdict::Warning,
            Verdict::NotChecked,
        ]
        .into_iter()
        .filter(|verdict| self.count(*verdict) > 0)
        .map(|verdict| (mark(verdict).1, self.counted(verdict)))
        .collect();
        let mut text = format!("\n{}   ", look.paint(BOLD, TITLE));
        text.push_str(&look.side_by_side(&counted, " · ", TITLE.len().saturating_add(3)));
        if look.coloured {
            let mut used = 0_usize;
            for group in &self.groups {
                let squares = group.findings.len();
                if used > 0 && used.saturating_add(squares).saturating_add(1) > look.width {
                    text.push('\n');
                    used = 0;
                } else if used > 0 {
                    text.push(' ');
                    used = used.saturating_add(1);
                }
                for finding in &group.findings {
                    text.push_str(&look.paint(mark(finding.verdict).1, "■"));
                }
                used = used.saturating_add(squares);
            }
            text.push('\n');
        }
        text.push('\n');
        let mut apart = true;
        for group in &self.groups {
            let group = look.group(group, all);
            let long = group.lines().nth(1).is_some();
            if long && !apart {
                text.push('\n');
            }
            text.push_str(&group);
            if long {
                text.push('\n');
            }
            apart = long;
        }
        if !all {
            let hint = "`bachctl doctor --all` shows every check in full.";
            if !apart {
                text.push('\n');
            }
            text.push_str(&look.block("", 0, hint, Some(FAINT)));
        }
        text
    }
}

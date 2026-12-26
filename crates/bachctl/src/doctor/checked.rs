use bach_status::{END, Status};

use super::lock::NoCheck;
use super::{Report, Verdict, shown};
use crate::look::{FAINT, Look};
use crate::{FAILED, REFUSED, read};

const NO_STATUS: &str = "Bach's answer does not say how the lock stands";
const NOT_KNOWN: &str = "It is not known whether the next lock would work";
const FINE: &str = "Nothing speaks against the next lock";

#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub who: String,
    pub status: Status,
}

pub fn answer(text: &str) -> Result<Answer, String> {
    let no = [REFUSED, FAILED]
        .iter()
        .find_map(|start| text.strip_prefix(start));
    if let Some(why) = no {
        return Err(why.trim_end().to_string());
    }
    let (who, status) = text.split_once('\n').ok_or(NO_STATUS)?;
    Ok(Answer {
        who: who.to_string(),
        status: read(status.strip_suffix(END).ok_or(NO_STATUS)?)?,
    })
}

pub struct Checked {
    report: Report,
    asked: Result<String, NoCheck>,
}

impl Checked {
    pub fn of(report: Report, asked: Result<String, NoCheck>) -> Checked {
        Checked { report, asked }
    }

    pub fn is_well(&self) -> bool {
        self.asked.is_ok() && !self.report.has_problems()
    }

    fn means(&self) -> Option<(Verdict, String)> {
        let found = |verdict| self.report.count(verdict);
        let which = match found(Verdict::Problem) {
            0 => None,
            1 => Some("problem above is"),
            _ => Some("problems above are"),
        };
        if let Some(which) = which {
            let not = format!("Do not rely on the lock before the {which} repaired.");
            return Some((Verdict::Problem, not));
        }
        self.asked.as_ref().ok()?;
        let (verdict, but) = match (found(Verdict::Warning), found(Verdict::NotChecked)) {
            (0, 0) => (Verdict::Fine, ""),
            (0, _) => (Verdict::NotChecked, ", but not everything could be checked"),
            (1, _) => (Verdict::Warning, ", but mind the warning above"),
            _ => (Verdict::Warning, ", but mind the warnings above"),
        };
        Some((verdict, format!("{FINE}{but}.")))
    }

    fn ends_with(&self) -> Vec<(Option<Verdict>, String)> {
        let asked = match &self.asked {
            Ok(who) => (None, format!("{who}.")),
            Err(NoCheck::NotKnown(why)) => {
                (Some(Verdict::NotChecked), format!("{NOT_KNOWN}: {why}"))
            }
            Err(NoCheck::NoLock(why)) => (Some(Verdict::Problem), why.clone()),
        };
        let means = self.means().map(|(verdict, line)| (Some(verdict), line));
        [asked].into_iter().chain(means).collect()
    }

    pub fn text(&self) -> String {
        let mut text = self.report.groups_told();
        for (_, line) in self.ends_with() {
            text.push_str(&shown(&line));
            text.push('\n');
        }
        text
    }

    pub fn drawn(&self, look: &Look) -> String {
        let look = &look.wide_enough();
        let mut text = self.report.groups_drawn(look);
        for (verdict, line) in self.ends_with() {
            text.push_str(&match verdict {
                Some(verdict) => look.marked(verdict, &shown(&line)),
                None => look.block("", 0, &shown(&line), Some(FAINT)),
            });
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OTHER_BACH;

    #[test]
    fn who_was_asked_comes_with_the_status_and_each_no_with_its_reason() {
        let who = "Bach asked nobody whether the next lock would work";
        let told = Status::default().told();
        let whole = Answer {
            who: who.to_string(),
            status: Status::default(),
        };
        assert_eq!(answer(&format!("{who}\n{told}")), Ok(whole));
        for (text, why) in [
            ("refused: there is no block\n", "there is no block"),
            ("failed: it is locked\n", "it is locked"),
            (who, NO_STATUS),
            (
                &format!("{who}\nbach status\nlock: open\n{END}"),
                OTHER_BACH,
            ),
            (&format!("{who}\n"), NO_STATUS),
            (&format!("{who}\n{}", told.replace(END, "")), NO_STATUS),
        ] {
            assert_eq!(answer(text), Err(why.to_string()), "{text}");
        }
    }
}

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::MAX_WORKSPACE;

const HEADER: &str = "bach-wm homes 1";
pub const HOMES_MOST: usize = 64 * 1024;
const NAME_MOST: usize = 128;

fn usable(name: &str) -> bool {
    (1..=NAME_MOST).contains(&name.len()) && !name.contains(char::is_control)
}

fn read_home(line: &str) -> Option<(u32, String)> {
    let (number, home) = line.strip_prefix("home ")?.split_once(' ')?;
    let number = number.parse().ok()?;
    ((1..=MAX_WORKSPACE).contains(&number) && usable(home)).then(|| (number, home.to_string()))
}

fn read_change(line: &str) -> Option<(u64, (u32, String))> {
    let (change, home) = line.split_once(' ')?;
    Some((change.parse().ok()?, read_home(home)?))
}

pub fn joined(there: &str, before: &str, now: &str) -> Option<String> {
    let mut homes = read(there)?;
    let last = before.lines().filter_map(read_change).map(|(at, _)| at);
    let last = last.max().unwrap_or(0);
    let changes = now.lines().filter_map(read_change);
    homes.extend(changes.filter(|(at, _)| *at > last).map(|(_, home)| home));
    let mut text = format!("{HEADER}\n");
    for (number, home) in homes {
        let _ = writeln!(text, "home {number} {home}");
    }
    Some(text)
}

fn read(text: &str) -> Option<BTreeMap<u32, String>> {
    let mut lines = text.lines();
    if text.len() > HOMES_MOST || lines.next().is_some_and(|first| first != HEADER) {
        return None;
    }
    Some(lines.filter_map(read_home).collect())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Homes {
    kept: BTreeMap<u32, String>,
    changed: BTreeMap<u32, u64>,
    changes: u64,
}

impl Homes {
    pub fn read(text: &str) -> Option<Homes> {
        Some(Homes {
            kept: read(text)?,
            ..Homes::default()
        })
    }

    pub fn kept(&self) -> &BTreeMap<u32, String> {
        &self.kept
    }

    pub fn moves(&mut self, number: u32, home: &str) {
        if self.kept.get(&number).is_some_and(|kept| kept == home) {
            return;
        }
        self.kept.insert(number, home.to_string());
        self.changes = self.changes.saturating_add(1);
        self.changed.insert(number, self.changes);
    }

    pub fn changed(&self) -> String {
        let mut text = String::new();
        for (number, change) in &self.changed {
            if let Some(home) = self.kept.get(number).filter(|home| usable(home)) {
                let _ = writeln!(text, "{change} home {number} {home}");
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &str) -> String {
        format!("{HEADER}\n{lines}")
    }

    #[test]
    fn only_what_changed_here_goes_into_a_file_that_another_one_wrote_too() {
        let mut homes = Homes::read(&text("home 1 Dell\nhome 2 Dell\n")).unwrap();
        homes.moves(1, "Dell");
        assert_eq!(homes.changed(), "");
        homes.moves(3, "panel");
        homes.moves(2, "panel");
        homes.moves(4, "a\nb");
        let first = homes.changed();
        assert_eq!(first, "2 home 2 panel\n1 home 3 panel\n");
        let there = text("home 1 LG\nhome 2 Dell\nhome 9 LG\n");
        let both = text("home 1 LG\nhome 2 panel\nhome 3 panel\nhome 9 LG\n");
        assert_eq!(joined(&there, "", &first), Some(both));
        homes.moves(9, "Dell");
        let there = text("home 2 LG\nhome 3 LG\n");
        let both = text("home 2 LG\nhome 3 LG\nhome 9 Dell\n");
        assert_eq!(joined(&there, &first, &homes.changed()), Some(both));
        let second = homes.changed();
        homes.moves(2, "Dell");
        let there = text("home 2 LG\nhome 9 LG\n");
        let both = text("home 2 Dell\nhome 9 LG\n");
        assert_eq!(joined(&there, &second, &homes.changed()), Some(both));
        assert_eq!(joined("bach-wm homes 2\n", "", &first), None);
        let new = text("home 2 panel\nhome 3 panel\n");
        assert_eq!(joined("", "", &first), Some(new));
    }

    #[test]
    fn a_workspace_that_goes_back_after_half_a_write_is_written_back() {
        let mut homes = Homes::read(&text("home 1 Dell\nhome 2 Dell\n")).unwrap();
        let before = homes.changed();
        homes.moves(1, "panel");
        let half = joined(&text("home 1 Dell\nhome 2 LG\n"), &before, &homes.changed());
        let half = half.unwrap();
        assert_eq!(half, text("home 1 panel\nhome 2 LG\n"));
        homes.moves(1, "Dell");
        assert_eq!(
            joined(&half, &before, &homes.changed()),
            Some(text("home 1 Dell\nhome 2 LG\n"))
        );
    }
}

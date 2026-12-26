use std::ffi::OsString;
use std::io::IsTerminal;
use std::os::fd::AsFd;

use rustix::termios::tcgetwinsize;

const WIDEST: usize = 100;
const USUAL: usize = 80;
const WITHOUT_MARKS: [&str; 2] = ["dumb", "linux"];
const LANGUAGE: [&str; 3] = ["LC_ALL", "LC_CTYPE", "LANG"];

pub const BOLD: &str = "1";
pub const FAINT: &str = "2";
pub const COMMAND: &str = "36";
pub const GOOD: &str = "32";
pub const OPEN: &str = "34";
pub const WARN: &str = "33";
pub const BAD: &str = "31";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub width: usize,
    pub coloured: bool,
}

impl Look {
    pub fn of<Out: IsTerminal + AsFd>(
        out: &Out,
        variable: impl Fn(&str) -> Option<OsString>,
    ) -> Option<Look> {
        if !out.is_terminal() {
            return None;
        }
        let columns = tcgetwinsize(out).ok().map(|size| size.ws_col);
        Look::on_a_terminal(columns, variable)
    }

    pub fn on_a_terminal(
        columns: Option<u16>,
        variable: impl Fn(&str) -> Option<OsString>,
    ) -> Option<Look> {
        let told = |name: &str| variable(name).filter(|value| !value.is_empty());
        let terminal = told("TERM")?;
        if WITHOUT_MARKS.iter().any(|name| terminal == *name) {
            return None;
        }
        let language = LANGUAGE.iter().find_map(|name| told(name))?;
        let language = language.to_string_lossy().to_ascii_lowercase();
        if !language.contains("utf-8") && !language.contains("utf8") {
            return None;
        }
        let columns = columns.filter(|columns| *columns > 0);
        Some(Look {
            width: columns.map_or(USUAL, usize::from).min(WIDEST),
            coloured: told("NO_COLOR").is_none(),
        })
    }

    pub fn paint(&self, colour: &str, text: &str) -> String {
        if self.coloured && !text.is_empty() {
            format!("\u{1b}[{colour}m{text}\u{1b}[0m")
        } else {
            text.to_string()
        }
    }

    pub fn block(&self, first: &str, indent: usize, text: &str, colour: Option<&str>) -> String {
        let room = self.width.saturating_sub(indent);
        let mut block = String::new();
        for (at, line) in wrapped(text, room).iter().enumerate() {
            if at == 0 {
                block.push_str(first);
            } else {
                block.push_str(&" ".repeat(indent));
            }
            match colour {
                Some(colour) => block.push_str(&self.paint(colour, line)),
                None => block.push_str(line),
            }
            block.push('\n');
        }
        block
    }

    pub fn side_by_side(&self, parts: &[(&str, String)], between: &str, indent: usize) -> String {
        let gap = between.chars().count();
        let mut line = String::new();
        let mut used = indent;
        for (at, (colour, part)) in parts.iter().enumerate() {
            let length = part.chars().count();
            if at > 0 && used.saturating_add(gap).saturating_add(length) > self.width {
                line.push('\n');
                line.push_str(&" ".repeat(indent));
                used = indent;
            } else if at > 0 {
                line.push_str(between);
                used = used.saturating_add(gap);
            }
            line.push_str(&self.paint(colour, part));
            used = used.saturating_add(length);
        }
        line.push('\n');
        line
    }
}

fn wrapped(text: &str, room: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut long = 0_usize;
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        let length = word.chars().count();
        if long > 0 && long.saturating_add(length).saturating_add(1) > room {
            lines.push(std::mem::take(&mut line));
            long = 0;
        }
        if long > 0 {
            line.push(' ');
            long = long.saturating_add(1);
        }
        line.push_str(word);
        long = long.saturating_add(length);
    }
    lines.push(line);
    lines
}

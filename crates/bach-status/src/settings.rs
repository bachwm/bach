use bach_config::MAX_ERRORS;
use serde::{Deserialize, Serialize};

use crate::line::{About, Line, Said};

#[derive(Serialize, Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    File,
    Kept,
    #[default]
    BuiltIn,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    Unreadable,
    Mistakes(usize),
    NotRead,
    Gone,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    pub source: Source,
    pub safe_mode: bool,
    pub trouble: Option<Trouble>,
}

pub fn standing(standing: Standing) -> String {
    said(standing).line(About::Rest, "").shown()
}

pub(crate) fn said(standing: Standing) -> Said {
    if standing.safe_mode {
        return Said::degraded(
            "built-in; ",
            "safe mode, the settings file and what Bach remembers are ignored",
        );
    }
    let using = match standing.source {
        Source::File => "the settings file",
        Source::Kept => "the last settings that worked",
        Source::BuiltIn => "the built-in settings",
    };
    let trouble = match standing.trouble {
        None if standing.source == Source::BuiltIn => {
            return Said::well("built-in; there is no settings file");
        }
        None => return Said::well(format!("from {using}")),
        Some(Trouble::Unreadable) => "the settings file cannot be read".to_string(),
        Some(Trouble::Mistakes(count)) => {
            let least = if count >= MAX_ERRORS { "at least " } else { "" };
            format!("the settings file has {least}{count} mistakes")
        }
        Some(Trouble::NotRead) => "the settings were not read in time".to_string(),
        Some(Trouble::Gone) => "the settings file is gone".to_string(),
    };
    Said::degraded("", format!("{trouble}; using {using}"))
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Commanded {
    pub settings: Vec<(Option<u64>, String, String)>,
    pub left_ms: Option<u64>,
    pub stopped: bool,
    pub switches: Option<String>,
}

impl Commanded {
    pub(crate) fn lines(&self) -> Vec<Line> {
        let rest = |label, says: String| Said::well(says).line(About::Rest, label);
        let mut lines = Vec::new();
        if !self.settings.is_empty() {
            let many = self.settings.len().to_string();
            lines.push(rest("changed with bachctl: ", many));
        }
        for (place, name, setting) in &self.settings {
            let whose = match place {
                Some(place) => format!("place {place} ({name})"),
                None => format!("{name}, not here"),
            };
            lines.push(rest("  ", format!("{whose}: {setting}")));
        }
        let Some(left) = self.left_ms else {
            return lines;
        };
        if let Some(switches) = &self.switches {
            lines.push(rest("screen profile on trial: ", switches.clone()));
        }
        let clock = match self.stopped {
            true => ", standing while the screens cannot be seen",
            false => "",
        };
        let seconds = left.div_ceil(1_000);
        lines.push(rest(
            "on trial: ",
            format!(
                "{seconds} s left{clock}; `bachctl keep` keeps the changes, `bachctl revert` puts them back"
            ),
        ));
        lines
    }
}

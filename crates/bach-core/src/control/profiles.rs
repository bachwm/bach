use super::changing::whole;

pub const UNCLEAR: &str = "`profile` alone lists the screen profiles; `profile use NAME`, `profile use --automatic`, `profile save NAME`, `profile rename NAME NEW-NAME`, `profile delete NAME` and `profile show NAME` do something with one";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Use(Option<String>),
    Save(String),
    Rename(String, String),
    Delete(String),
    Show(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub name: String,
    pub saved: bool,
    pub fits: bool,
    pub monitors: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profiles {
    pub all: Vec<Told>,
    pub in_use: Option<String>,
    pub automatic: bool,
}

fn quoted(text: &str) -> Option<Vec<&str>> {
    let mut names = Vec::new();
    let mut rest = text;
    loop {
        let (name, after) = rest.strip_prefix('"')?.split_once('"')?;
        names.push(name);
        if after.is_empty() {
            return Some(names);
        }
        rest = after.strip_prefix(' ')?;
    }
}

fn named(what: &str, names: &str) -> Option<Asked> {
    let own = |name: &str| name.to_string();
    match (what, quoted(names)?.as_slice()) {
        ("use", [name]) => Some(Asked::Use(Some(own(name)))),
        ("save", [name]) => Some(Asked::Save(own(name))),
        ("rename", [name, new]) => Some(Asked::Rename(own(name), own(new))),
        ("delete", [name]) => Some(Asked::Delete(own(name))),
        ("show", [name]) => Some(Asked::Show(own(name))),
        _ => None,
    }
}

pub fn asked(line: &str) -> Option<Asked> {
    match line {
        "automatic" => Some(Asked::Use(None)),
        _ => {
            let (what, names) = line.split_once(' ')?;
            named(what, names)
        }
    }
}

pub fn asked_of(line: &str) -> Option<(Asked, Option<u64>)> {
    let saw = |word: &str| match word {
        "none" => Some(None),
        number => whole(number).map(Some),
    };
    let (what, rest) = line.split_once(' ')?;
    match what {
        "automatic" => Some((Asked::Use(None), saw(rest)?)),
        "use" => {
            let (trial, names) = rest.split_once(' ')?;
            Some((named(what, names)?, saw(trial)?))
        }
        _ => Some((named(what, rest)?, None)),
    }
}

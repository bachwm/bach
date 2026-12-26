use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::lock::service;
use super::machine::{Machine, last_part};

const TAKE_A_FILE: [&str; 2] = ["include", "substack"];
const TAKES_A_WHOLE_FILE: &str = "@include";
const FILES_AT_MOST: usize = 32;
const LOGIN: &str = "login";
const FAILLOCK: &str = "pam_faillock.so";
const AFTER_A_WRONG_ONE: &str = "authfail";
const TALLY: &str = "pam_tally2.so";

pub struct Rule<'a> {
    pub file: &'a Path,
    pub module: &'a str,
    pub arguments: Vec<&'a str>,
    pub is_optional: bool,
}

impl Rule<'_> {
    fn counts_wrong_passwords(&self) -> bool {
        match self.module {
            FAILLOCK => self.arguments.contains(&AFTER_A_WRONG_ONE),
            module => module == TALLY,
        }
    }
}

enum Asked<'a> {
    File(&'a str),
    Module {
        module: &'a str,
        arguments: Vec<&'a str>,
        is_optional: bool,
    },
}

fn whole_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut whole = String::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        match line.strip_suffix('\\') {
            Some(begun) => {
                whole.push_str(begun);
                whole.push(' ');
            }
            None => {
                whole.push_str(line);
                lines.push(std::mem::take(&mut whole));
            }
        }
    }
    lines.push(whole);
    lines
}

fn asked_in(line: &str) -> Option<Asked<'_>> {
    let (kind, rest) = line.trim().split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    if kind == TAKES_A_WHOLE_FILE {
        return rest.split_whitespace().next().map(Asked::File);
    }
    if !kind.trim_start_matches('-').eq_ignore_ascii_case("auth") {
        return None;
    }
    let (control, rest) = match rest.strip_prefix('[') {
        Some(several) => several.split_once(']')?,
        None => rest.split_once(char::is_whitespace)?,
    };
    let mut words = rest.split_whitespace();
    let asked = words.next()?;
    let is = |word: &&str| control.eq_ignore_ascii_case(word);
    Some(match TAKE_A_FILE.iter().any(is) {
        true => Asked::File(asked),
        false => Asked::Module {
            module: last_part(asked),
            arguments: words.collect(),
            is_optional: is(&"optional"),
        },
    })
}

pub fn first_rule<T>(
    machine: &Machine,
    name: &str,
    finds: impl Fn(&Rule) -> Option<T>,
) -> Result<Option<T>, String> {
    let mut waiting: Vec<PathBuf> = service(machine, name).into_iter().collect();
    let mut read = BTreeSet::new();
    while let Some(file) = waiting.pop() {
        if read.contains(&file) {
            continue;
        }
        if read.len() == FILES_AT_MOST {
            return Err(format!(
                "its rules stand in more than {FILES_AT_MOST} files"
            ));
        }
        let text = machine.read(&file)?.unwrap_or_default();
        for line in whole_lines(&String::from_utf8_lossy(&text)) {
            match asked_in(&line) {
                Some(Asked::Module {
                    module,
                    arguments,
                    is_optional,
                }) => {
                    let found = finds(&Rule {
                        file: &file,
                        module,
                        arguments,
                        is_optional,
                    });
                    if found.is_some() {
                        return Ok(found);
                    }
                }
                Some(Asked::File(name)) => {
                    let another = service(machine, name);
                    waiting.push(another.ok_or_else(|| {
                        format!(
                            "{} takes the rules of `{name}`, which is not there",
                            file.display()
                        )
                    })?);
                }
                None => {}
            }
        }
        read.insert(file);
    }
    Ok(None)
}

pub fn login_counts_wrong_passwords(machine: &Machine) -> Result<bool, String> {
    if service(machine, LOGIN).is_none() {
        return Err(format!("{LOGIN} has no rules in /etc/pam.d"));
    }
    let counts = |rule: &Rule| rule.counts_wrong_passwords().then_some(());
    Ok(first_rule(machine, LOGIN, counts)?.is_some())
}

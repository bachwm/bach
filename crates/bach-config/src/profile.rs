use super::syntax::{Node, Value};
use super::{Errors, Names, Output, Outputs, main_screen, one};

pub const MAX_PROFILES: usize = 32;
pub const MAX_PROFILE_OUTPUTS: usize = 8;
pub const MAX_PROFILE_NAME_CHARACTERS: usize = 32;

const PROFILE_TAKES: &str = "`profile` takes its name in quotes, as in `profile \"Desk\"`: 1 to 32 letters, digits, spaces, `.`, `_`, `+` and `-`, beginning and ending with none of the spaces and not beginning with `-`";
const PROFILE_BLOCK: &str = "`profile` takes a block with one `output` block for each of its monitors, as in `profile \"Desk\" { output \"name\" { scale 1.5 } }`";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub outputs: Vec<Output>,
    pub main_screen: Vec<String>,
}

pub fn profile_name_fits(name: &str) -> bool {
    let allowed = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '+' | '-');
    !name.is_empty()
        && name.chars().count() <= MAX_PROFILE_NAME_CHARACTERS
        && name.chars().all(allowed)
        && !name.starts_with([' ', '-'])
        && !name.ends_with(' ')
}

fn profile_name(value: &Value) -> Option<&str> {
    match value {
        Value::Text(name) if profile_name_fits(name) => Some(name),
        _ => None,
    }
}

struct Found<'a> {
    name: Option<&'a str>,
    at: usize,
    outputs: Outputs<'a>,
    main_screen: Vec<(&'a str, usize)>,
}

#[derive(Default)]
pub(super) struct Profiles<'a> {
    found: Vec<Found<'a>>,
    blocks: usize,
}

impl<'a> Profiles<'a> {
    pub(super) fn add(&mut self, node: &'a Node, errors: &mut Errors<'_>) {
        self.blocks += 1;
        if self.blocks == MAX_PROFILES + 1 {
            errors.add(
                node.at,
                format!("the file has more than {MAX_PROFILES} `profile` blocks"),
            );
        }
        let name = one(node, PROFILE_TAKES, errors, profile_name);
        if let Some(first) = self
            .found
            .iter()
            .find(|found| name.is_some() && found.name == name)
        {
            errors.again(node.at, first.at, |earlier| {
                format!(
                    "the profile {:?} is given twice; the first time is on line {earlier}",
                    name.unwrap_or_default()
                )
            });
        }
        let mut outputs = Outputs::new(MAX_PROFILE_OUTPUTS, "this profile");
        let mut main = None;
        match node.children.as_deref() {
            None | Some([]) => errors.add(node.at, PROFILE_BLOCK),
            Some(children) => {
                for child in children {
                    if child.name == "output" {
                        outputs.add(child, errors);
                    } else if child.name == "main-screen" {
                        if let Some((first, _)) = main {
                            errors.again(child.at, first, |earlier| {
                                format!(
                                    "`main-screen` is set twice in this block; the first time is on line {earlier}"
                                )
                            });
                        } else {
                            main = Some((child.at, main_screen(child, errors)));
                        }
                    } else {
                        errors.add(
                            child.at,
                            format!("a `profile` block has no setting `{}`", child.name),
                        );
                    }
                }
                if outputs.blocks == 0 && main.is_some() {
                    errors.add(node.at, PROFILE_BLOCK);
                }
            }
        }
        if self.found.len() < MAX_PROFILES {
            self.found.push(Found {
                name,
                at: node.at,
                outputs,
                main_screen: main.map(|(_, names)| names).unwrap_or_default(),
            });
        }
    }

    pub(super) fn checked(self, names: &Names<'a>, errors: &mut Errors<'_>) -> Vec<Profile> {
        let mut profiles = Vec::new();
        for Found {
            name,
            outputs,
            main_screen,
            ..
        } in self.found
        {
            outputs.chains(errors);
            outputs.overlaps(names, errors);
            if outputs.blocks <= MAX_PROFILE_OUTPUTS {
                for (copied, at) in &outputs.copied {
                    if !outputs
                        .named
                        .keys()
                        .any(|named| names.covers(copied, named))
                    {
                        errors.add(
                            *at,
                            format!(
                                "{copied:?} is not one of the monitors of this profile; `mirror` takes the name that an `output` block of the same profile has"
                            ),
                        );
                    }
                }
                for (main, at) in &main_screen {
                    let known = outputs
                        .named
                        .keys()
                        .any(|named| names.same(main, named).is_some());
                    if !known && outputs.blocks > 0 {
                        errors.add(
                            *at,
                            format!(
                                "{main:?} is not one of the monitors of this profile; `main-screen` in a profile takes the names of its monitors"
                            ),
                        );
                    }
                }
            }
            profiles.push(Profile {
                name: name.unwrap_or_default().to_string(),
                outputs: outputs.found,
                main_screen: main_screen
                    .into_iter()
                    .map(|(name, _)| name.to_string())
                    .collect(),
            });
        }
        profiles
    }
}

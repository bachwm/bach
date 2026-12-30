use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;

use bach_config::with_value_in;
use bach_file::{edits, understood};

use crate::power::NO_HOME;

const PROGRAM: &str = "bach-tablet";
pub const FILE: &str = "config.kdl";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hand {
    pub left_handed: bool,
    pub trouble: Option<String>,
}

pub struct Keeper {
    file: Option<PathBuf>,
    path: Option<OsString>,
}

impl Keeper {
    pub fn named(named: impl Fn(&str) -> Option<OsString>) -> Keeper {
        let folder = bach_file::of_settings(&named);
        Keeper {
            file: folder.map(|folder| folder.join("bach").join(FILE)),
            path: named("PATH"),
        }
    }

    pub fn looks(&self, hand: &mut Hand) {
        let Some(file) = &self.file else { return };
        match understood(file, &bach_file::read(file), bach_config::read) {
            Ok(settings) => {
                let tablet = settings.and_then(|settings| settings.tablet);
                let left_handed = tablet.and_then(|tablet| tablet.left_handed);
                *hand = Hand {
                    left_handed: left_handed == Some(true),
                    trouble: None,
                };
            }
            Err(problems) => hand.trouble = problems.into_iter().next(),
        }
    }

    pub fn turns(&self, left_handed: bool) -> Result<(), String> {
        let file = self.file.as_ref().ok_or(NO_HOME)?;
        let value = if left_handed { "yes" } else { "no" };
        edits(file, bach_config::read, |text| {
            with_value_in(text, "tablet", "left-handed", value)
        })
    }

    pub fn selects(&self) -> Result<(), String> {
        let mut program = Command::new(PROGRAM);
        program.envs(self.path.iter().map(|path| ("PATH", path)));
        let started = program.stdin(Stdio::null()).spawn();
        let mut started = started.map_err(|error| format!("{PROGRAM}: {error}"))?;
        thread::spawn(move || started.wait());
        Ok(())
    }
}

#[cfg(test)]
mod tests;

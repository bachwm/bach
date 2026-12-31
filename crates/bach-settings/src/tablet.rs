use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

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
    picker: Option<io::Result<Child>>,
}

impl Keeper {
    pub fn named(named: impl Fn(&str) -> Option<OsString>) -> Keeper {
        let folder = bach_file::of_settings(&named);
        Keeper {
            file: folder.map(|folder| folder.join("bach").join(FILE)),
            path: named("PATH"),
            picker: None,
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

    pub fn selects(&mut self) {
        let mut program = Command::new(PROGRAM);
        program.envs(self.path.iter().map(|path| ("PATH", path)));
        program.stdin(Stdio::null()).stderr(Stdio::piped());
        self.picker = Some(program.spawn());
    }

    pub fn failed(&mut self) -> Option<String> {
        let runs = |picker: &mut io::Result<Child>| {
            let picker = picker.as_mut().map(Child::try_wait);
            matches!(picker, Ok(Ok(None)))
        };
        let ended = self.picker.take_if(|picker| !runs(picker))?;
        match ended.and_then(Child::wait_with_output) {
            Ok(ended) if ended.status.success() => None,
            Ok(ended) => {
                let said = String::from_utf8_lossy(&ended.stderr);
                Some(said.trim().lines().next().unwrap_or(PROGRAM).to_owned())
            }
            Err(error) => Some(format!("{PROGRAM}: {error}")),
        }
    }
}

#[cfg(test)]
mod tests;

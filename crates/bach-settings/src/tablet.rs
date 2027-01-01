use std::ffi::OsString;
use std::io;
use std::process::{Child, Command, Stdio};

const PROGRAM: &str = "bach-tablet";

pub struct Picker {
    path: Option<OsString>,
    runs: Option<io::Result<Child>>,
}

impl Picker {
    pub fn named(named: impl Fn(&str) -> Option<OsString>) -> Picker {
        Picker {
            path: named("PATH"),
            runs: None,
        }
    }

    pub fn starts(&mut self) {
        self.failed();
        if self.runs.is_none() {
            let mut program = Command::new(PROGRAM);
            program.envs(self.path.iter().map(|path| ("PATH", path)));
            self.runs = Some(program.stdin(Stdio::null()).spawn());
        }
    }

    pub fn failed(&mut self) -> Option<String> {
        let ended = self.runs.take()?.and_then(|mut picker| {
            let ended = picker.try_wait()?;
            if ended.is_none() {
                self.runs = Some(Ok(picker));
            }
            Ok(ended)
        });
        let why = match ended {
            Ok(ended) => ended.filter(|ended| !ended.success())?.to_string(),
            Err(error) => error.to_string(),
        };
        Some(format!("{PROGRAM}: {why}"))
    }
}

#[cfg(test)]
mod tests;

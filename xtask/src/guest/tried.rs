use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::Path;
use std::process::{Child, Command};

use rustix::fs::{Mode, OFlags, open};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

const PROMPT: &str = "login: ";
const LONGEST: usize = 4096;

pub fn terminal() -> Result<(File, OwnedFd), String> {
    let cannot = |e: rustix::io::Errno| format!("cannot open a terminal: {e}");
    let ours =
        openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC).map_err(cannot)?;
    grantpt(&ours)
        .and_then(|()| unlockpt(&ours))
        .map_err(cannot)?;
    let other = ptsname(&ours, Vec::new()).map_err(cannot)?;
    let theirs = open(
        &other,
        OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(cannot)?;
    Ok((File::from(ours), theirs))
}

pub fn runs_on(
    command: &mut Command,
    terminal: OwnedFd,
    errors: Option<File>,
) -> Result<Child, String> {
    let copy = || {
        terminal
            .try_clone()
            .map_err(|e| format!("cannot copy a terminal: {e}"))
    };
    command
        .stdin(copy()?)
        .stdout(copy()?)
        .stderr(errors.map_or_else(copy, |errors| Ok(errors.into()))?)
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", command.get_program().display()))
}

pub fn answered(guard: &Path, name: &str, answer: &str) -> Result<(Option<i32>, String), String> {
    let (mut terminal, theirs) = terminal()?;
    let mut tried = runs_on(
        Command::new(guard).args(["--try", name]).env_clear(),
        theirs,
        None,
    )?;
    let mut said = String::new();
    let mut answers = Some(answer);
    let mut bytes = [0; 256];
    while let Ok(read @ 1..) = terminal.read(&mut bytes)
        && said.len() < LONGEST
    {
        said.push_str(&String::from_utf8_lossy(
            bytes.get(..read).unwrap_or_default(),
        ));
        if said.contains(PROMPT)
            && let Some(answer) = answers.take()
        {
            terminal
                .write_all(format!("{answer}\r").as_bytes())
                .map_err(|e| format!("cannot type into a terminal: {e}"))?;
        }
    }
    let ended = tried.wait().map_err(|e| format!("a trial is gone: {e}"))?;
    Ok((ended.code(), said))
}

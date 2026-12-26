use std::path::Path;
use std::process::Command;

pub struct Pinned<'a> {
    pub repo: &'a str,
    pub commit: &'a str,
}

impl Pinned<'_> {
    pub fn fetch(&self, folder: &Path) -> Result<(), String> {
        let git = |args: &[&str]| {
            let mut command = Command::new("git");
            command.arg("-C").arg(folder).args(args);
            command
        };
        succeeds(Command::new("git").args(["init", "--quiet"]).arg(folder))?;
        succeeds(&mut git(&[
            "fetch",
            "--quiet",
            "--depth",
            "1",
            self.repo,
            self.commit,
        ]))?;
        succeeds(&mut git(&["checkout", "--quiet", "FETCH_HEAD"]))?;
        let head = git(&["rev-parse", "HEAD"])
            .output()
            .map_err(|e| format!("cannot ask git which commit it fetched: {e}"))?;
        if String::from_utf8_lossy(&head.stdout).trim() == self.commit {
            Ok(())
        } else {
            Err(format!(
                "{} did not give the pinned commit {}",
                self.repo, self.commit
            ))
        }
    }
}

pub fn succeeds(command: &mut Command) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|e| format!("cannot start {command:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?} failed ({status})"))
    }
}

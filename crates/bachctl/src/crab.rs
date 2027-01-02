use std::io::ErrorKind;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAM: &str = "bach-crab";

pub fn become_the_crab() -> String {
    let program = beside(std::env::current_exe().ok().as_deref(), PROGRAM);
    let error = Command::new(&program).exec();
    if error.kind() == ErrorKind::NotFound {
        return format!(
            "the game is not installed: there is no {PROGRAM} beside bachctl or in PATH"
        );
    }
    format!("cannot run {}: {error}", program.display())
}

pub fn beside(own: Option<&Path>, program: &str) -> PathBuf {
    own.and_then(Path::parent)
        .map(|folder| folder.join(program))
        .filter(|program| program.is_file())
        .unwrap_or_else(|| PathBuf::from(program))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crab_beside_bachctl_comes_before_the_one_in_the_path() {
        let folder = std::env::temp_dir().join(format!("bachctl-crab-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let own = folder.join("bachctl");
        assert_eq!(beside(Some(&own), PROGRAM), PathBuf::from(PROGRAM));
        std::fs::write(folder.join(PROGRAM), "").unwrap();
        assert_eq!(beside(Some(&own), PROGRAM), folder.join(PROGRAM));
        assert_eq!(beside(None, PROGRAM), PathBuf::from(PROGRAM));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

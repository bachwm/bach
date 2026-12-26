use std::io::{self, Write};
use std::process::ExitCode;

pub const NUMBER: &str = env!("CARGO_PKG_VERSION");
pub const COMMIT: Option<&str> = option_env!("BACH_BUILT_FROM");
const ASKS: &str = "--version";
const SHORT: usize = 12;

pub fn asked(program: &str) -> Option<ExitCode> {
    let mut words = std::env::args_os().skip(1);
    let asks = words.next().is_some_and(|word| word == ASKS) && words.next().is_none();
    asks.then(|| {
        let _ = io::stdout().write_all(told(program, COMMIT).as_bytes());
        ExitCode::SUCCESS
    })
}

pub fn line() -> String {
    in_short(COMMIT)
}

fn told(program: &str, commit: Option<&str>) -> String {
    let from = match commit {
        Some(commit) => format!("built from commit {commit}"),
        None => "built without the name of a commit".to_string(),
    };
    format!("{program} {NUMBER}\n{from}\n")
}

fn in_short(commit: Option<&str>) -> String {
    match commit {
        Some(commit) => format!(
            "{NUMBER} (commit {})",
            commit.get(..SHORT).unwrap_or(commit)
        ),
        None => format!("{NUMBER} (no commit named)"),
    }
}

#[cfg(test)]
mod given;

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str = "1882da3ad6399315181b9e09d4f8d8dbd565b809";

    #[test]
    fn the_first_line_is_the_name_and_the_number_alone() {
        for commit in [Some(LONG), None] {
            let told = told("bach-wm", commit);
            assert_eq!(told.lines().next(), Some(&*format!("bach-wm {NUMBER}")));
            assert_eq!(told.lines().count(), 2);
            assert_eq!(told.contains(LONG), commit.is_some());
        }
    }

    #[test]
    fn one_line_has_the_number_and_the_start_of_the_commit() {
        assert_eq!(
            in_short(Some(LONG)),
            format!("{NUMBER} (commit 1882da3ad639)")
        );
        assert_eq!(
            in_short(Some("1882da3")),
            format!("{NUMBER} (commit 1882da3)")
        );
        assert_eq!(in_short(None), format!("{NUMBER} (no commit named)"));
    }
}

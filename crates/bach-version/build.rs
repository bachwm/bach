use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "src/given.rs"]
mod given;

use given::{GIVEN, given, is_commit};

fn main() -> Result<(), String> {
    println!("cargo::rerun-if-env-changed={GIVEN}");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/given.rs");
    let commit = match given(env::var(GIVEN))? {
        None if env::var("PROFILE").is_ok_and(|profile| profile == "release") => checked_out(),
        commit => commit,
    };
    if let Some(commit) = commit {
        println!("cargo::rustc-env=BACH_BUILT_FROM={commit}");
    }
    Ok(())
}

fn checked_out() -> Option<String> {
    let folder = env::var_os("CARGO_MANIFEST_DIR")?;
    let root = Path::new(&folder).join("../..").canonicalize().ok()?;
    let of_this_source = git(&root, &["rev-parse", "--show-toplevel"])?;
    if Path::new(&of_this_source).canonicalize().ok()? != root {
        return None;
    }
    for file in tells_the_commit(&root) {
        println!("cargo::rerun-if-changed={}", file.display());
    }
    git(&root, &["rev-parse", "HEAD"]).filter(|commit| is_commit(commit))
}

fn tells_the_commit(root: &Path) -> Vec<PathBuf> {
    let within = |name: &str| {
        let file = git(root, &["rev-parse", "--git-path", name])?;
        Some(root.join(file))
    };
    let branch = git(root, &["symbolic-ref", "--quiet", "HEAD"]).and_then(|branch| {
        let file = within(&branch)?;
        let there = file.ancestors().find(|path| path.exists())?;
        Some(there.to_path_buf())
    });
    ["HEAD", "logs/HEAD", "packed-refs"]
        .into_iter()
        .filter_map(within)
        .filter(|file| file.exists())
        .chain(branch)
        .collect()
}

fn git(root: &Path, words: &[&str]) -> Option<String> {
    let told = Command::new("git")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .arg("-C")
        .arg(root)
        .args(words)
        .output()
        .ok()?;
    let text = String::from_utf8(told.stdout).ok()?;
    let text = text.trim_end_matches('\n');
    (told.status.success() && !text.is_empty()).then(|| text.to_string())
}

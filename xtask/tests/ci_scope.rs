use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use xtask::workspace_root;

static NEXT: AtomicU32 = AtomicU32::new(0);

const LIST: &str = ".github/documents-read-by-tests";

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new() -> io::Result<Repo> {
        let root = std::env::temp_dir().join(format!(
            "bach-ci-scope-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root)?;
        let repo = Repo(root);
        repo.git(&["init", "--quiet", "--initial-branch=main"])?;
        repo.write(LIST, "guide/listed.md\n")?;
        repo.write("guide/listed.md", "a\n")?;
        repo.write("guide/plan.md", "a\n")?;
        repo.write("crates/a.rs", "a\n")?;
        repo.commit("base")?;
        Ok(repo)
    }

    fn git(&self, words: &[&str]) -> io::Result<String> {
        let out = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(words)
            .current_dir(&self.0)
            .output()?;
        if !out.status.success() {
            return Err(io::Error::other(format!("git {words:?}: {out:?}")));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    fn write(&self, path: &str, text: &str) -> io::Result<()> {
        let path = self.0.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)
    }

    fn commit(&self, words: &str) -> io::Result<String> {
        self.git(&["add", "--all"])?;
        self.git(&["commit", "--quiet", "--allow-empty", "-m", words])?;
        self.git(&["rev-parse", "HEAD"])
    }

    fn scope(&self, base: &str) -> io::Result<Output> {
        Command::new("bash")
            .arg(workspace_root().join(".github/ci-scope.sh"))
            .args([base, "HEAD"])
            .current_dir(&self.0)
            .output()
    }

    fn says(&self, base: &str) -> io::Result<String> {
        let out = self.scope(base)?;
        if !out.status.success() {
            return Err(io::Error::other(format!("{out:?}")));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

fn change(files: &[&str]) -> io::Result<String> {
    let repo = Repo::new()?;
    let base = repo.git(&["rev-parse", "HEAD"])?;
    for file in files {
        repo.write(file, "changed\n")?;
    }
    repo.commit("change")?;
    repo.says(&base)
}

#[test]
fn a_change_of_documents_alone_needs_no_checks() {
    assert_eq!(change(&["guide/plan.md"]).unwrap(), "code=false\n");
    assert_eq!(
        change(&["guide/plan.md", "README.md", "guide/adr/9999-a.md"]).unwrap(),
        "code=false\n"
    );
}

#[test]
fn a_change_of_anything_else_needs_every_check() {
    assert_eq!(change(&["crates/a.rs"]).unwrap(), "code=true\n");
    assert_eq!(
        change(&["guide/plan.md", "crates/a.rs"]).unwrap(),
        "code=true\n"
    );
    assert_eq!(change(&["guide/picture.png"]).unwrap(), "code=true\n");
    assert_eq!(change(&[LIST]).unwrap(), "code=true\n");
}

#[test]
fn a_document_that_a_test_reads_needs_every_check() {
    assert_eq!(change(&["guide/listed.md"]).unwrap(), "code=true\n");
    assert_eq!(
        change(&["guide/plan.md", "guide/listed.md"]).unwrap(),
        "code=true\n"
    );
}

#[test]
fn a_list_with_windows_line_endings_still_matches() {
    let repo = Repo::new().unwrap();
    repo.write(LIST, "guide/listed.md\r\n").unwrap();
    let base = repo.commit("crlf").unwrap();
    repo.write("guide/listed.md", "changed\n").unwrap();
    repo.commit("change").unwrap();
    assert_eq!(repo.says(&base).unwrap(), "code=true\n");
}

#[test]
fn a_list_that_cannot_be_read_fails_and_says_nothing() {
    let repo = Repo::new().unwrap();
    let base = repo.git(&["rev-parse", "HEAD"]).unwrap();
    repo.write("guide/listed.md", "changed\n").unwrap();
    repo.commit("change").unwrap();
    fs::remove_file(repo.0.join(LIST)).unwrap();
    let out = repo.scope(&base).unwrap();
    assert!(!out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
}

fn result(words: &[&str]) -> io::Result<(bool, String)> {
    let out = Command::new("bash")
        .arg(workspace_root().join(".github/ci-result.sh"))
        .args(words)
        .output()?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}

#[test]
fn the_result_passes_only_when_every_check_that_had_to_run_passed() {
    assert!(
        result(&["success", "true", "success", "success"])
            .unwrap()
            .0
    );
    assert!(
        result(&["success", "false", "skipped", "skipped"])
            .unwrap()
            .0
    );
    let (passed, said) = result(&["success", "true", "success", "failure"]).unwrap();
    assert!(!passed);
    assert!(said.contains("WLCS: failure"), "{said}");
    assert!(
        !result(&["success", "true", "skipped", "skipped"])
            .unwrap()
            .0
    );
    assert!(
        !result(&["success", "false", "success", "skipped"])
            .unwrap()
            .0
    );
    assert!(!result(&["failure", "", "skipped", "skipped"]).unwrap().0);
}

#[test]
fn the_result_fails_when_what_changed_gave_no_answer() {
    let (passed, said) = result(&["success", "", "skipped", "skipped"]).unwrap();
    assert!(!passed);
    assert!(said.contains("no answer"), "{said}");
    assert!(
        !result(&["success", "maybe", "skipped", "skipped"])
            .unwrap()
            .0
    );
}

#[test]
fn a_document_of_the_agents_needs_every_check() {
    assert_eq!(change(&[".claude/agents/coder.md"]).unwrap(), "code=true\n");
}

#[test]
fn a_removed_document_is_still_a_document() {
    let repo = Repo::new().unwrap();
    let base = repo.git(&["rev-parse", "HEAD"]).unwrap();
    fs::remove_file(repo.0.join("guide/plan.md")).unwrap();
    repo.commit("gone").unwrap();
    assert_eq!(repo.says(&base).unwrap(), "code=false\n");
}

#[test]
fn nothing_changed_still_runs_every_check() {
    let repo = Repo::new().unwrap();
    let base = repo.git(&["rev-parse", "HEAD"]).unwrap();
    repo.commit("empty").unwrap();
    assert_eq!(repo.says(&base).unwrap(), "code=true\n");
}

#[test]
fn a_base_that_cannot_be_read_fails_and_says_nothing() {
    let repo = Repo::new().unwrap();
    let out = repo
        .scope("0123456789abcdef0123456789abcdef01234567")
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
}

fn sources(dir: &Path, into: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            if !path.ends_with("target") {
                sources(&path, into)?;
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
    Ok(())
}

fn named_documents(root: &Path, file: &Path, text: &str) -> Vec<String> {
    let here = file.parent().unwrap_or(root);
    let mut named = Vec::new();
    for (end, _) in text.match_indices(".md\"") {
        let before = text.get(..end + 3).unwrap_or_default();
        let Some(start) = before.rfind('"') else {
            continue;
        };
        let literal = before.get(start + 1..).unwrap_or_default();
        let mut places = vec![here.join(literal)];
        if let Some(at) = literal.find("docs/") {
            places.push(root.join(literal.get(at..).unwrap_or_default()));
        }
        for place in places {
            if let Ok(path) = place.canonicalize()
                && let Ok(inside) = path.strip_prefix(root.join("docs"))
            {
                named.push(format!("docs/{}", inside.to_string_lossy()));
                break;
            }
        }
    }
    named
}

#[test]
fn a_document_is_found_by_its_whole_quoted_name() {
    let repo = Repo::new().unwrap();
    let source = "crates/one/x.rs";
    for file in [source, "docs/ci/a page.md", "docs/another.md"] {
        repo.write(file, "a\n").unwrap();
    }
    let root = repo.0.canonicalize().unwrap();
    let text = format!(
        "let a = {q}docs/ci/a page.md{q}; let b = include_str!({q}../../docs/another.md{q});",
        q = '"'
    );
    assert_eq!(
        named_documents(&root, &root.join(source), &text),
        ["docs/ci/a page.md", "docs/another.md"]
    );
}

#[test]
fn every_document_a_test_can_read_is_listed() {
    let root = workspace_root().canonicalize().unwrap();
    let listed = fs::read_to_string(root.join(LIST)).unwrap();
    assert!(
        !listed.contains('\r'),
        "{LIST} must end its lines with a bare newline"
    );
    let listed: Vec<&str> = listed.lines().collect();
    let mut files = Vec::new();
    sources(&root.join("crates"), &mut files).unwrap();
    sources(&root.join("xtask"), &mut files).unwrap();
    let mut missing = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        for document in named_documents(&root, &file, &text) {
            if !listed.contains(&document.as_str()) {
                missing.push(format!("{} names {document}", file.display()));
            }
        }
    }
    assert!(missing.is_empty(), "add these to {LIST}: {missing:#?}");
    for document in &listed {
        assert!(
            root.join(document).is_file(),
            "{LIST} lists {document}, which is not there"
        );
    }
}

use std::fs::{self, File};
use std::io::ErrorKind;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::guest::installed;
use crate::pinned::{Pinned, succeeds};

const SOURCE: Pinned<'_> = Pinned {
    repo: "https://github.com/Supreeeme/xwayland-satellite",
    commit: "024fb12d91dea0910ab86b8b587e8f61be99231d",
};
const PATCHES: &str = "vendor/xwayland-satellite";
pub const LIBRARY: &str = "vendor/wayland-backend";
const PROGRAM: &str = "bach-xwayland-satellite";
const USAGE: &str = "usage: cargo xtask satellite [--to FOLDER | --test]";
const TESTS_NEED: &str =
    "the tests run with a real one (on Arch: xorg-xwayland; on Debian and Ubuntu: xwayland)";
const NEEDS: &str = "building it needs clang, xcb and xcb-util-cursor (on Arch: clang libxcb xcb-util-cursor; on Debian and Ubuntu: clang libclang-dev libxcb1-dev libxcb-cursor-dev)";

struct Patch {
    path: PathBuf,
    text: String,
}

pub fn run(root: &Path, words: &[String]) -> Result<(), String> {
    let to = match words {
        [] => Some(root.join("target/release")),
        [flag, folder] if flag == "--to" => Some(PathBuf::from(folder)),
        [flag] if flag == "--test" => None,
        _ => return Err(USAGE.to_string()),
    };
    let work = root.join("target/xwayland-satellite");
    let _alone = alone(&work)?;
    let patches = patches(&root.join(PATCHES))?;
    let source = ready(&SOURCE, &patches, &work)?;
    let target = work.join("target");
    let library = library(&root.join(LIBRARY))?;
    let cargo = |args: &[&str], more: &[(&str, &Path)]| {
        succeeds(
            Command::new(env!("CARGO"))
                .current_dir(&source)
                .env("CARGO_TARGET_DIR", &target)
                .envs(more.iter().copied())
                .args(args)
                .args(["--locked", "--config", &library]),
        )
        .map_err(|problem| format!("{problem}; {NEEDS}"))
    };
    let Some(to) = to else {
        installed("Xwayland").map_err(|problem| format!("{problem}; {TESTS_NEED}"))?;
        let sockets = Sockets::new()?;
        return cargo(&["test"], &[("XDG_RUNTIME_DIR", &sockets.0)]);
    };
    cargo(&["build", "--quiet", "--release"], &[])?;
    let put = put(&target.join("release/xwayland-satellite"), &to)?;
    println!(
        "satellite: {} is ready; Bach starts it for X11 apps when it finds it in PATH, and Xwayland too",
        put.display()
    );
    Ok(())
}

pub fn library(folder: &Path) -> Result<String, String> {
    let folder = folder
        .to_str()
        .ok_or_else(|| format!("cargo cannot be told {}", folder.display()))?;
    let folder = toml::Value::from(folder);
    Ok(format!("patch.crates-io.wayland-backend.path={folder}"))
}

pub fn source(root: &Path, to: &Path) -> Result<(), String> {
    let patches = patches(&root.join(PATCHES))?;
    prepare(&SOURCE, &patches, to)?;
    let git = to.join(".git");
    fs::remove_dir_all(&git).map_err(|e| format!("cannot remove {}: {e}", git.display()))
}

struct Sockets(PathBuf);

impl Sockets {
    fn new() -> Result<Sockets, String> {
        let name = |number: u32| format!("/tmp/bach-sat-{}-{number}", std::process::id());
        let mut number = 0;
        loop {
            let folder = PathBuf::from(name(number));
            match fs::DirBuilder::new().mode(0o700).create(&folder) {
                Ok(()) => return Ok(Sockets(folder)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists && number < 1000 => number += 1,
                Err(e) => return Err(format!("cannot create {}: {e}", folder.display())),
            }
        }
    }
}

impl Drop for Sockets {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn alone(work: &Path) -> Result<File, String> {
    let path = work.join("lock");
    fs::create_dir_all(work).map_err(|e| format!("cannot create {}: {e}", work.display()))?;
    let lock = File::create(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    lock.lock()
        .map_err(|e| format!("cannot lock {}: {e}", path.display()))?;
    Ok(lock)
}

fn patches(folder: &Path) -> Result<Vec<Patch>, String> {
    let problem = |e: std::io::Error| format!("cannot read {}: {e}", folder.display());
    let mut paths = Vec::new();
    for entry in fs::read_dir(folder).map_err(problem)? {
        let path = entry.map_err(problem)?.path();
        if path.extension().is_some_and(|kind| kind == "patch") {
            paths.push(path);
        }
    }
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let text = fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            Ok(Patch { path, text })
        })
        .collect()
}

fn ready(source: &Pinned<'_>, patches: &[Patch], work: &Path) -> Result<PathBuf, String> {
    let (folder, stamped) = (work.join("source"), work.join("stamp"));
    let wanted = |tree: String| format!("{tree}\n{}", stamp(source, patches));
    let kept = fs::read_to_string(&stamped).ok();
    if kept.is_some() && kept == tree(&folder).ok().map(wanted) {
        return Ok(folder);
    }
    println!(
        "satellite: fetching xwayland-satellite {} and applying {} fixes",
        source.commit,
        patches.len()
    );
    prepare(source, patches, &folder)?;
    fs::write(&stamped, wanted(tree(&folder)?))
        .map_err(|e| format!("cannot write {}: {e}", stamped.display()))?;
    Ok(folder)
}

fn tree(folder: &Path) -> Result<String, String> {
    let git = |args: &[&str]| {
        let mut command = Command::new("git");
        command
            .arg("--git-dir")
            .arg(folder.join(".git"))
            .arg("--work-tree")
            .arg(folder)
            .args(args);
        command
    };
    succeeds(git(&["add", "--all", "--force", "."]).current_dir(folder))?;
    let named = git(&["write-tree"])
        .output()
        .map_err(|e| format!("cannot ask git what is in {}: {e}", folder.display()))?;
    if named.status.success() {
        Ok(String::from_utf8_lossy(&named.stdout).trim().to_string())
    } else {
        Err(format!("git cannot say what is in {}", folder.display()))
    }
}

fn stamp(source: &Pinned<'_>, patches: &[Patch]) -> String {
    let texts = patches.iter().map(|patch| patch.text.as_str());
    std::iter::once(source.commit)
        .chain(texts)
        .collect::<Vec<&str>>()
        .join("\n")
}

fn prepare(source: &Pinned<'_>, patches: &[Patch], folder: &Path) -> Result<(), String> {
    if folder.exists() {
        fs::remove_dir_all(folder)
            .map_err(|e| format!("cannot remove {}: {e}", folder.display()))?;
    }
    source.fetch(folder)?;
    patches.iter().try_for_each(|patch| {
        succeeds(
            Command::new("git")
                .arg("-C")
                .arg(folder)
                .arg("apply")
                .arg(&patch.path),
        )
    })
}

fn put(built: &Path, to: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
    let path = to.join(PROGRAM);
    let (partial, file) = own_file(to)?;
    copied(built, file)
        .and_then(|()| fs::rename(&partial, &path))
        .map_err(|e| {
            let _ = fs::remove_file(&partial);
            format!("cannot write {}: {e}", path.display())
        })?;
    Ok(path)
}

fn own_file(to: &Path) -> Result<(PathBuf, File), String> {
    let name = |number: u32| to.join(format!(".{PROGRAM}.{}.{number}", std::process::id()));
    let mut number = 0;
    loop {
        let partial = name(number);
        match File::create_new(&partial) {
            Ok(file) => return Ok((partial, file)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists && number < 1000 => number += 1,
            Err(e) => return Err(format!("cannot create {}: {e}", partial.display())),
        }
    }
}

fn copied(built: &Path, mut file: File) -> std::io::Result<()> {
    let mut built = File::open(built)?;
    std::io::copy(&mut built, &mut file)?;
    file.set_permissions(built.metadata()?.permissions())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Child;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Tmp {
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("bach-satellite-{}-{next}", std::process::id());
            let tmp = std::env::temp_dir().join(name);
            fs::create_dir(&tmp).unwrap();
            Tmp(tmp)
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn git(folder: &Path, args: &[&str]) -> String {
        let done = Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
        String::from_utf8(done.stdout).unwrap().trim().to_string()
    }

    fn upstream(tmp: &Tmp) -> (String, String) {
        let repo = tmp.0.join("upstream");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "--quiet"]);
        let mut commits = ["one\ntwo\nthree\n", "newer\n"].map(|text| {
            fs::write(repo.join("lines"), text).unwrap();
            git(&repo, &["add", "lines"]);
            git(&repo, &["commit", "--quiet", "-m", "lines"]);
            git(&repo, &["rev-parse", "HEAD"])
        });
        (repo.display().to_string(), std::mem::take(&mut commits[0]))
    }

    fn fixes(tmp: &Tmp, fixes: &[(&str, &str, &str)]) -> Vec<Patch> {
        let folder = tmp.0.join("fixes");
        fs::create_dir_all(&folder).unwrap();
        for (name, from, to) in fixes {
            let text = format!(
                "--- a/lines\n+++ b/lines\n@@ -1,3 +1,3 @@\n{}",
                from.lines()
                    .zip(to.lines())
                    .map(|(old, new)| if old == new {
                        format!(" {old}\n")
                    } else {
                        format!("-{old}\n+{new}\n")
                    })
                    .collect::<String>()
            );
            fs::write(folder.join(name), text).unwrap();
        }
        patches(&folder).unwrap()
    }

    #[test]
    fn the_pinned_commit_is_fetched_and_the_fixes_go_in_by_their_names() {
        let tmp = Tmp::new();
        let (repo, commit) = upstream(&tmp);
        let source = Pinned {
            repo: &repo,
            commit: &commit,
        };
        let folder = tmp.0.join("source");
        let fixes = fixes(
            &tmp,
            &[
                ("02-b.patch", "one\n2\nthree\n", "one\n2\n3\n"),
                ("01-a.patch", "one\ntwo\nthree\n", "one\n2\nthree\n"),
                ("notes.txt", "", ""),
            ],
        );
        for _ in 0..2 {
            prepare(&source, &fixes, &folder).unwrap();
            let lines = fs::read_to_string(folder.join("lines")).unwrap();
            assert_eq!(lines, "one\n2\n3\n");
        }
    }

    #[test]
    fn a_fix_that_does_not_fit_and_a_commit_that_is_not_there_are_errors() {
        let tmp = Tmp::new();
        let (repo, commit) = upstream(&tmp);
        let folder = tmp.0.join("source");
        let fixes = fixes(&tmp, &[("01-a.patch", "1\ntwo\nthree\n", "1\n2\nthree\n")]);
        let prepared = |commit: &str, fixes: &[Patch]| {
            let source = Pinned {
                repo: &repo,
                commit,
            };
            prepare(&source, fixes, &folder)
        };
        assert!(prepared(&commit, &fixes).unwrap_err().contains("01-a"));
        assert!(prepared(&"0".repeat(40), &[]).is_err());
        assert!(prepared("HEAD", &[]).unwrap_err().contains("HEAD"));
    }

    #[test]
    fn another_commit_or_another_fix_is_built_anew() {
        let tmp = Tmp::new();
        let one = fixes(&tmp, &[("01-a.patch", "a\n", "b\n")]);
        let two = fixes(&tmp, &[("01-a.patch", "a\n", "c\n")]);
        let source = |commit| Pinned { repo: "", commit };
        let first = stamp(&source("1"), &one);
        assert_eq!(first, stamp(&source("1"), &one));
        assert_ne!(first, stamp(&source("2"), &one));
        assert_ne!(first, stamp(&source("1"), &two));
        assert_ne!(first, stamp(&source("1"), &[]));
    }

    #[test]
    fn a_source_that_someone_changed_is_made_anew_and_no_other() {
        let tmp = Tmp::new();
        let (repo, commit) = upstream(&tmp);
        let source = Pinned {
            repo: &repo,
            commit: &commit,
        };
        let one = fixes(
            &tmp,
            &[("01-a.patch", "one\ntwo\nthree\n", "one\n2\nthree\n")],
        );
        let ready = || ready(&source, &one, &tmp.0);
        let folder = ready().unwrap();
        let lines = folder.join("lines");
        let changes: [&dyn Fn(); 3] = [
            &|| fs::write(&lines, "one\ntwo\nthree\n").unwrap(),
            &|| fs::remove_file(&lines).unwrap(),
            &|| fs::write(folder.join("more"), "more").unwrap(),
        ];
        for change in changes {
            change();
            ready().unwrap();
            assert_eq!(fs::read_to_string(&lines).unwrap(), "one\n2\nthree\n");
            assert!(!folder.join("more").exists());
        }
        fs::rename(&repo, tmp.0.join("gone")).unwrap();
        ready().unwrap();
        fs::remove_dir_all(folder.join(".git")).unwrap();
        assert!(ready().is_err());
    }

    #[test]
    fn two_that_put_the_program_into_one_folder_do_not_mix_it() {
        let tmp = Tmp::new();
        let to = tmp.0.join("bin");
        let built = ["a", "b", "c", "d"].map(|name| {
            let path = tmp.0.join(name);
            fs::write(&path, name.repeat(1 << 20)).unwrap();
            path
        });
        std::thread::scope(|scope| {
            for built in &built {
                let to = &to;
                scope.spawn(move || {
                    for _ in 0..20 {
                        put(built, to).unwrap();
                    }
                });
            }
        });
        let there = fs::read(to.join(PROGRAM)).unwrap();
        assert!(built.iter().any(|built| fs::read(built).unwrap() == there));
        assert_eq!(fs::read_dir(&to).unwrap().count(), 1);
        assert!(put(&tmp.0.join("nothing"), &to).is_err());
        assert_eq!(fs::read_dir(&to).unwrap().count(), 1);
    }

    fn started(path: &Path, args: &[&str], longest: Duration) -> Result<Child, String> {
        let end = Instant::now() + longest;
        loop {
            match Command::new(path).args(args).spawn() {
                Ok(child) => return Ok(child),
                Err(e) if e.kind() == ErrorKind::ExecutableFileBusy && Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => return Err(format!("cannot start {}: {e}", path.display())),
            }
        }
    }

    #[test]
    fn a_program_that_runs_is_replaced() {
        let longest = Duration::from_secs(10);
        let tmp = Tmp::new();
        let to = tmp.0.join("bin");
        let path = put(Path::new("/bin/sleep"), &to).unwrap();
        let mut running = started(&path, &["60"], longest).unwrap();
        let again = put(Path::new("/bin/true"), &to);
        running.kill().unwrap();
        running.wait().unwrap();
        assert_eq!(again, Ok(path.clone()));
        let mut new = started(&path, &[], longest).unwrap();
        assert!(new.wait().unwrap().success());
        assert_eq!(fs::read_dir(&to).unwrap().count(), 1);

        let _written = File::options().append(true).open(&path).unwrap();
        let busy = started(&path, &[], Duration::from_millis(50)).unwrap_err();
        assert!(busy.contains(PROGRAM), "{busy}");
    }

    #[test]
    fn the_sockets_of_the_tests_have_a_short_folder_of_their_own() {
        let both = [Sockets::new().unwrap(), Sockets::new().unwrap()];
        let folders = both.each_ref().map(|sockets| sockets.0.clone());
        assert_ne!(folders[0], folders[1]);
        for folder in &folders {
            assert!(folder.as_os_str().len() < 40, "{}", folder.display());
            let mode = folder.metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
            fs::write(folder.join("socket"), "").unwrap();
        }
        drop(both);
        assert!(folders.iter().all(|folder| !folder.exists()));
    }

    #[test]
    fn cargo_is_told_where_the_corrected_library_is_whatever_its_path_holds() {
        for folder in ["/a/b", "/a \"b\" \\c'd/ü"] {
            let told: toml::Table = library(Path::new(folder)).unwrap().parse().unwrap();
            let path = &told["patch"]["crates-io"]["wayland-backend"]["path"];
            assert_eq!(path.as_str(), Some(folder));
        }
    }

    fn stays_inside(fix: &str) -> bool {
        let inside = |file: &str| {
            let known = ["src/", "tests/", "testwl/", "wl_drm/src/"];
            ["Cargo.lock", "Cargo.toml"].contains(&file)
                || known.iter().any(|folder| file.starts_with(folder))
        };
        let side = |file: &str, side: &str| {
            file == "/dev/null" || file.strip_prefix(side).is_some_and(inside)
        };
        let (mut files, mut names) = (0, 0);
        let good = fix.lines().all(|line| {
            if let Some(both) = line.strip_prefix("diff --git ") {
                files += 1;
                let (old, new) = both.split_at_checked(both.len() / 2).unwrap_or_default();
                let old = old.strip_prefix("a/");
                if old.is_some() && old == new.strip_prefix(" b/") {
                    names += 2;
                    return old.is_some_and(inside);
                }
                return true;
            }
            let renamed = ["rename from ", "rename to ", "copy from ", "copy to "];
            let renamed = renamed.iter().find_map(|kind| line.strip_prefix(kind));
            names += usize::from(renamed.is_some());
            let old = line.strip_prefix("--- ");
            let new = line.strip_prefix("+++ ");
            renamed.is_none_or(inside)
                && old.is_none_or(|old| side(old, "a/"))
                && new.is_none_or(|new| side(new, "b/"))
        });
        good && files > 0 && names == 2 * files
    }

    #[test]
    fn the_fixes_in_the_repository_change_only_the_program_and_its_tests() {
        let fixes = patches(&crate::workspace_root().join(PATCHES)).unwrap();
        assert!(!fixes.is_empty());
        for fix in fixes {
            assert!(stays_inside(&fix.text), "{}", fix.path.display());
        }
        assert_eq!(SOURCE.commit.len(), 40);
    }

    #[test]
    fn bach_and_the_program_speak_the_same_protocol_for_ending_an_app() {
        let root = crate::workspace_root();
        let ours = fs::read_to_string(root.join("crates/bach-core/protocol/bach-x11-v1.xml"));
        let fixes = patches(&root.join(PATCHES)).unwrap();
        let theirs = fixes.iter().find_map(|fix| {
            let from = "+++ b/wl_drm/src/bach-x11-v1.xml\n";
            fix.text.split_once(from).map(|(_, rest)| rest)
        });
        let theirs: String = theirs
            .unwrap()
            .lines()
            .skip(1)
            .map_while(|line| line.strip_prefix('+'))
            .flat_map(|line| [line, "\n"])
            .collect();
        assert_eq!(theirs, ours.unwrap());
    }

    #[test]
    fn a_fix_that_deletes_or_renames_another_file_is_noticed() {
        let tmp = Tmp::new();
        let repo = tmp.0.join("repo");
        fs::create_dir_all(repo.join("src")).unwrap();
        git(&repo, &["init", "--quiet"]);
        for file in ["build.rs", "src/lib.rs", "src/two words.rs", "two words.rs"] {
            fs::write(repo.join(file), format!("{file}\n").repeat(20)).unwrap();
        }
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "--quiet", "-m", "both"]);
        let after = |step: &[&str]| {
            git(&repo, step);
            let sides = ["--src-prefix=a/", "--dst-prefix=b/"];
            let fix = git(
                &repo,
                &["diff", "--cached", "-M", sides[0], sides[1], "HEAD"],
            );
            git(&repo, &["reset", "--quiet", "--hard"]);
            assert!(!fix.is_empty());
            stays_inside(&fix)
        };
        assert!(after(&["mv", "src/lib.rs", "src/main.rs"]));
        assert!(after(&["rm", "--quiet", "src/lib.rs"]));
        assert!(after(&["rm", "--quiet", "src/two words.rs"]));
        assert!(after(&[
            "mv",
            "src/two words.rs",
            "src/three more words.rs"
        ]));
        assert!(!after(&["rm", "--quiet", "two words.rs"]));
        assert!(!after(&["mv", "two words.rs", "src/three more words.rs"]));
        assert!(!after(&["mv", "src/two words.rs", "three more words.rs"]));
        assert!(!after(&["rm", "--quiet", "build.rs"]));
        assert!(!after(&["mv", "build.rs", "src/build.rs"]));
        assert!(!after(&["mv", "src/lib.rs", "lib.rs"]));
        assert!(!stays_inside("nothing\n"));
        assert!(!stays_inside("diff --git a/src/lib.rs b/build.rs\n"));
    }
}

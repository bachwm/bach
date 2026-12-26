use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::notices::{Notices, built_in};
use crate::pinned::succeeds;
use crate::satellite;

const USAGE: &str = "usage: cargo xtask source [--libraries] FOLDER";
const OF_OUR_WORK: [&str; 3] = [".claude", ".github", "docs/ci"];
pub const PROGRAMS: [&str; 12] = [
    "bach-core",
    "bach-crab",
    "bach-guard",
    "bach-lock",
    "bach-map",
    "bach-power",
    "bach-logout",
    "bach-screenshot",
    "bach-settings",
    "bach-theme",
    "bach-wm",
    "bachctl",
];
const FONTS: [(&str, &str); 2] = [
    ("the font Manrope", "crates/bach-look/font/OFL.txt"),
    ("the font Heebo", "crates/bach-look/font/OFL-Heebo.txt"),
];
const PROTOCOL: &str = "crates/bach-core/protocol/bach-wm-v1.xml";
const COMMIT: &str = "commit";
const NOTICES: &str = "licences/BUILT-IN.txt";
const LIBRARIES: &str = "--libraries";
const LANGUAGE: &str = "licences/RUST.html";
const SATELLITE: &str = "xwayland-satellite";
const WORKS_MOST: u32 = 1000;

pub fn run(root: &Path, words: &[String]) -> Result<(), String> {
    let (folder, libraries) = match words {
        [folder] if folder != LIBRARIES => (folder, false),
        [flag, folder] if flag == LIBRARIES => (folder, true),
        _ => return Err(USAGE.to_string()),
    };
    let to = PathBuf::from(folder);
    fs::create_dir_all(&to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
    let work = Work::new(&root.join("target"))?;
    let commit = git(root, &["rev-parse", "HEAD"])?;
    let when = git(root, &["show", "--no-patch", "--format=%ct", &commit])?;
    let manifest = git(root, &["show", &format!("{commit}:Cargo.toml")])?;
    let named = format!("bach-{}", version(&manifest)?);
    let source = work.0.join(&named);
    unpacks(root, &commit, &source)?;
    writes(&source.join(LANGUAGE), &library_of_rust(&source)?)?;
    writes(&source.join(COMMIT), &format!("{commit}\n"))?;
    satellite::source(&source, &source.join(SATELLITE))?;
    writes(&source.join(NOTICES), &notices(&source)?)?;
    let archive = packs(&work.0, &named, &when, &to)?;
    println!(
        "source: {} holds commit {commit}; what is not committed is not in it",
        archive.display()
    );
    if libraries {
        let named = format!("{named}-libraries");
        let libraries = work.0.join(&named);
        fetches_libraries(&source, &libraries)?;
        writes(&libraries.join(COMMIT), &format!("{commit}\n"))?;
        let archive = packs(&work.0, &named, &when, &to)?;
        println!("source: {} holds the libraries", archive.display());
    }
    Ok(())
}

fn packs(within: &Path, name: &str, when: &str, to: &Path) -> Result<PathBuf, String> {
    let archive = to.join(format!("{name}.tar.gz"));
    let half = to.join(format!("{name}.half"));
    succeeds(
        Command::new("tar")
            .arg("--create")
            .args(["--use-compress-program", "gzip --no-name"])
            .args(["--sort=name", "--owner=0", "--group=0", "--numeric-owner"])
            .args(["--mode=u=rwX,go=rX", &format!("--mtime=@{when}")])
            .arg("--file")
            .arg(&half)
            .arg("--directory")
            .arg(within)
            .arg(name),
    )?;
    fs::rename(&half, &archive).map_err(|e| format!("cannot name {}: {e}", archive.display()))?;
    Ok(archive)
}

fn fetches_libraries(source: &Path, to: &Path) -> Result<(), String> {
    let patched = satellite::library(&source.join(satellite::LIBRARY))?;
    let satellite = source.join(SATELLITE);
    let both: [(&Path, &str, &[&str]); 2] = [
        (source, "bach", &[]),
        (&satellite, SATELLITE, &["--config", &patched]),
    ];
    for (folder, name, more) in both {
        succeeds(
            Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
                .current_dir(folder)
                .args(["vendor", "--quiet", "--locked", "--versioned-dirs"])
                .args(more)
                .arg(to.join(name)),
        )?;
    }
    Ok(())
}

struct Work(PathBuf);

impl Work {
    fn new(within: &Path) -> Result<Work, String> {
        let problem = |e: std::io::Error| format!("cannot work in {}: {e}", within.display());
        fs::create_dir_all(within).map_err(problem)?;
        let within = within.canonicalize().map_err(problem)?;
        for number in 0..WORKS_MOST {
            let folder = within.join(format!("source-{}-{number}", std::process::id()));
            match fs::create_dir(&folder) {
                Ok(()) => return Ok(Work(folder)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(problem(e)),
            }
        }
        Err(problem(ErrorKind::AlreadyExists.into()))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn version(manifest: &str) -> Result<String, String> {
    let manifest: toml::Table = manifest
        .parse()
        .map_err(|e| format!("cannot read the committed Cargo.toml: {e}"))?;
    manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("package")?.get("version")?.as_str())
        .map(str::to_string)
        .ok_or_else(|| "the committed Cargo.toml has no version".to_string())
}

fn git(root: &Path, words: &[&str]) -> Result<String, String> {
    says(Command::new("git").arg("-C").arg(root).args(words))
}

fn says(command: &mut Command) -> Result<String, String> {
    let output = command
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("cannot start {command:?}: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(format!("{command:?} failed ({})", output.status))
    }
}

fn unpacks(root: &Path, commit: &str, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
    let packed = to.with_extension("tar");
    succeeds(
        Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["archive", "--format=tar", "--output"])
            .arg(&packed)
            .args([commit, "--", "."])
            .args(OF_OUR_WORK.map(|path| format!(":(exclude){path}"))),
    )?;
    succeeds(
        Command::new("tar")
            .arg("--extract")
            .arg("--file")
            .arg(&packed)
            .arg("--directory")
            .arg(to),
    )?;
    fs::remove_file(&packed).map_err(|e| format!("cannot remove {}: {e}", packed.display()))
}

pub fn notices(source: &Path) -> Result<String, String> {
    let mut notices = Notices::new(source)?;
    notices.takes(&built_in(source, &PROGRAMS, &[])?)?;
    let satellite = source.join(SATELLITE);
    if satellite.is_dir() {
        let patched = satellite::library(&source.join(satellite::LIBRARY))?;
        let more = ["--config".to_string(), patched];
        notices.takes(&built_in(&satellite, &["xwayland-satellite"], &more)?)?;
        notices.add(SATELLITE, &reads(&satellite.join("LICENSE"))?);
    }
    for (whose, path) in FONTS {
        notices.add(whose, &reads(&source.join(path))?);
    }
    let protocol = reads(&source.join(PROTOCOL))?;
    let notice = protocol
        .split_once("<copyright>")
        .and_then(|(_, rest)| rest.split_once("</copyright>"))
        .ok_or_else(|| format!("{PROTOCOL} has no copyright notice"))?;
    notices.add("the window manager protocol bach-wm-v1", notice.0);
    notices.written()
}

fn library_of_rust(root: &Path) -> Result<String, String> {
    let home = says(
        Command::new("rustc")
            .current_dir(root)
            .env_remove("RUSTUP_TOOLCHAIN")
            .args(["--print", "sysroot"]),
    )?;
    texts_of_rust(Path::new(&home))
}

fn texts_of_rust(home: &Path) -> Result<String, String> {
    reads(&home.join("share/doc/rust/COPYRIGHT-library.html")).map_err(|why| {
        format!(
            "{why}; the Rust that rustup installs has this file, that of a distribution may not"
        )
    })
}

fn reads(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn writes(path: &Path, text: &str) -> Result<(), String> {
    let folder = path.parent().unwrap_or(path);
    fs::create_dir_all(folder)
        .and_then(|()| fs::write(path, text))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_run_works_in_a_folder_of_its_own_and_removes_nothing_else() {
        let within = std::env::temp_dir().join(format!("bach-source-{}", std::process::id()));
        let _ = fs::remove_dir_all(&within);
        let there = within.join("source");
        fs::create_dir_all(&there).unwrap();
        fs::write(there.join("archive"), "kept").unwrap();
        let first = Work::new(&within).unwrap();
        fs::write(first.0.join("half"), "of the first").unwrap();
        let second = Work::new(&within).unwrap();
        assert_ne!(first.0, second.0);
        drop(second);
        assert!(first.0.join("half").exists());
        drop(first);
        let left: Vec<_> = fs::read_dir(&within).unwrap().collect();
        assert_eq!(left.len(), 1);
        assert_eq!(fs::read_to_string(there.join("archive")).unwrap(), "kept");
        fs::remove_dir_all(within).unwrap();
    }

    #[test]
    fn a_rust_without_its_licence_texts_is_told_with_the_way_out() {
        let why = texts_of_rust(Path::new("/there/is/no/rust")).unwrap_err();
        assert!(why.contains("COPYRIGHT-library.html"), "{why}");
        assert!(why.contains("the Rust that rustup installs"), "{why}");
    }

    #[test]
    fn the_archive_is_called_by_the_version_that_is_committed() {
        let written = "[workspace.package]\nversion = \"0.2.0\"\n";
        assert_eq!(version(written).as_deref(), Ok("0.2.0"));
        assert!(version("[workspace]\n").is_err());
    }
}

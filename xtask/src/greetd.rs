use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::pinned::{Pinned, succeeds};
use crate::vm::publish;

const SOURCE: Pinned<'_> = Pinned {
    repo: "https://github.com/kennylevinsen/greetd",
    commit: "08efe60feceea8c81f9571c666880ff1e1c2e3ff",
};
const VERSION: &str = "0.10.3";
pub const PROGRAM: &str = "bach-vm-greetd";
const LIBRARIES: [&str; 2] = ["libpam.so", "libpam_misc.so"];

pub fn built(cache: &Path) -> Result<PathBuf, String> {
    let folder = cache.join(format!("greetd-{}", SOURCE.commit));
    let program = folder.join("greetd");
    let lock = cache.join("greetd.lock");
    let held = File::create(&lock).map_err(|e| format!("cannot open {}: {e}", lock.display()))?;
    held.lock()
        .map_err(|e| format!("cannot lock {}: {e}", lock.display()))?;
    if program.is_file() {
        return Ok(program);
    }
    println!("vm: fetching and building greetd {VERSION}");
    let work = folder.join("work");
    emptied(&work)?;
    let (source, libraries) = (work.join("source"), work.join("libraries"));
    for folder in [&source, &libraries] {
        fs::create_dir_all(folder)
            .map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    SOURCE.fetch(&source)?;
    for name in LIBRARIES {
        let link = libraries.join(name);
        fs::write(&link, format!("INPUT(-l:{name}.0)\n"))
            .map_err(|e| format!("cannot write {}: {e}", link.display()))?;
    }
    let target = work.join("target");
    let flags = format!(
        "--cap-lints=allow\u{1f}-Lnative={}",
        libraries
            .to_str()
            .ok_or("the compiler cannot be told the folder of the cache")?
    );
    succeeds(
        Command::new(env!("CARGO"))
            .current_dir(&source)
            .env("CARGO_TARGET_DIR", &target)
            .env("CARGO_ENCODED_RUSTFLAGS", flags)
            .args(["build", "--quiet", "--release", "--locked", "-p", "greetd"]),
    )?;
    publish(&target.join("release/greetd"), &program)?;
    emptied(&work)?;
    Ok(program)
}

fn emptied(folder: &Path) -> Result<(), String> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(format!("cannot remove {}: {e}", folder.display()))
        }
        _ => Ok(()),
    }
}

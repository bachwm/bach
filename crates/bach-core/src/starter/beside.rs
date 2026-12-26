use std::fs::File;
use std::io::{self, Error};
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;

use rustix::fs::{Mode, OFlags, open};

pub(super) const TAKEN_AT_THE_START: &str = "could not be used when Bach started";
const PROGRAM: [u8; 4] = *b"\x7fELF";

pub(super) fn bach<T>(name: &str, kept: impl FnOnce(File) -> io::Result<T>) -> Result<T, String> {
    opened(name)
        .and_then(kept)
        .map_err(|error| format!("`{name}` beside bach {TAKEN_AT_THE_START}: {error}"))
}

pub(super) fn path_of(file: &File) -> String {
    format!("/proc/self/fd/{}", file.as_raw_fd())
}

pub(super) fn program(name: &str) -> Option<File> {
    let file = opened(name).ok()?;
    let mut begins = [0; PROGRAM.len()];
    file.read_exact_at(&mut begins, 0).ok()?;
    (begins == PROGRAM).then_some(file)
}

fn opened(name: &str) -> io::Result<File> {
    let path = std::env::current_exe()?.with_file_name(name);
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let file = File::from(open(path, flags, Mode::empty())?);
    if !file.metadata()?.is_file() {
        return Err(Error::other("it is no ordinary file"));
    }
    Ok(file)
}

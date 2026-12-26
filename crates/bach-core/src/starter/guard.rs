use std::fs::File;
use std::io::{self, Error, ErrorKind, Read};
use std::os::fd::OwnedFd;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
use rustix::io::Errno;
use rustix::process::{Resource, getrlimit};

use super::{GREETD, GUARD, LOGIN_STAGE, beside};

#[derive(Clone, Copy)]
pub(super) struct Part {
    flag: &'static str,
    told: &'static [&'static str],
}

pub(super) const LOCKS: Part = Part {
    flag: "--lock",
    told: &[],
};
pub(super) const LOOKS: Part = Part {
    flag: "--look",
    told: &[],
};
pub(super) const LOGS_IN: Part = Part {
    flag: "--login",
    told: &[GREETD, LOGIN_STAGE],
};
const LANGUAGE: [&str; 4] = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"];

const MOST: u64 = 512 * 1024 * 1024;

pub(super) struct Guard {
    copy: Option<File>,
    file: File,
}

impl Guard {
    pub(super) fn beside_bach(name: &str) -> Result<Guard, String> {
        beside::bach(name, |file| Guard::of(file, sealed_copy))
    }

    fn of(file: File, copies: impl FnOnce(&File) -> io::Result<File>) -> io::Result<Guard> {
        let copy = match copies(&file) {
            Err(error) if runs_nothing_from_memory(&error) => None,
            copy => Some(copy?),
        };
        Ok(Guard { copy, file })
    }

    pub(super) fn starts(&self, part: Part, line: &OwnedFd) -> io::Result<Child> {
        let started = match &self.copy {
            Some(copy) => starts_from(copy, part, line.try_clone()?),
            None => return starts_from(&self.file, part, line.try_clone()?),
        };
        match started {
            Err(error) if runs_nothing_from_memory(&error) => {
                starts_from(&self.file, part, line.try_clone()?)
            }
            started => started,
        }
    }
}

fn runs_nothing_from_memory(error: &Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::PermissionDenied | ErrorKind::Unsupported
    )
}

fn starts_from(file: &File, part: Part, line: OwnedFd) -> io::Result<Child> {
    let told = LANGUAGE
        .iter()
        .chain(part.told)
        .filter_map(|name| Some((name, std::env::var_os(name)?)));
    #[expect(
        clippy::disallowed_methods,
        reason = "the starter holds no handle a program could keep (ADR 0191)"
    )]
    Command::new(beside::path_of(file))
        .arg0(GUARD)
        .arg(part.flag)
        .env_clear()
        .envs(told)
        .stdin(Stdio::from(line))
        .process_group(0)
        .spawn()
}

fn sealed_copy(file: &File) -> io::Result<File> {
    let before = file.metadata()?;
    let length = before.len();
    fits(length, getrlimit(Resource::Fsize).current)?;
    let mut copy = empty_program()?;
    let copied = io::copy(&mut file.take(length), &mut copy)?;
    let after = file.metadata()?;
    if copied != length || after.len() != length || after.modified()? != before.modified()? {
        return Err(Error::other("it was written to while Bach started"));
    }
    let seals = SealFlags::WRITE | SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL;
    fcntl_add_seals(&copy, seals)?;
    Ok(copy)
}

fn fits(length: u64, limit: Option<u64>) -> io::Result<()> {
    let most = limit.unwrap_or(MOST).min(MOST);
    if length > most {
        return Err(Error::other(format!(
            "it has {length} bytes, and no more than {most} can be copied into memory"
        )));
    }
    Ok(())
}

fn empty_program() -> io::Result<File> {
    let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
    let made = match memfd_create(GUARD, flags | MemfdFlags::EXEC) {
        Err(Errno::INVAL) => memfd_create(GUARD, flags),
        made => made,
    };
    Ok(File::from(made?))
}

#[cfg(test)]
mod tests {
    use std::fs::Permissions;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixStream;
    use std::path::Path;

    use super::super::beside::TAKEN_AT_THE_START;
    use super::*;

    fn program(name: &str) -> File {
        let folder = ["/usr/bin", "/bin"].map(Path::new);
        let path = folder.map(|folder| folder.join(name));
        let path = path.iter().find(|path| path.exists()).expect("a program");
        File::open(path).expect("it opens")
    }

    fn ends_well(guard: &Guard) -> io::Result<bool> {
        let (line, _) = UnixStream::pair().expect("a line");
        let mut child = guard.starts(LOCKS, &line.into())?;
        Ok(child.wait().expect("an end").success())
    }

    fn with(copy: File, file: &str) -> Guard {
        let file = program(file);
        Guard::of(file, |_| Ok(copy)).expect("a guard")
    }

    fn copy(name: &str) -> File {
        sealed_copy(&program(name)).expect("a copy")
    }

    #[test]
    fn the_copy_is_what_runs() {
        assert!(ends_well(&with(copy("true"), "false")).expect("a start"));
        assert!(!ends_well(&with(copy("false"), "true")).expect("a start"));
        let nothing = empty_program().expect("a file");
        let error = ends_well(&with(nothing, "true")).expect_err("no program");
        assert_eq!(error.raw_os_error(), Some(Errno::NOEXEC.raw_os_error()));
    }

    #[test]
    fn the_file_runs_only_where_no_program_may_run_from_memory() {
        let forbidden = copy("false");
        let mode = Permissions::from_mode(0o600);
        forbidden.set_permissions(mode).expect("a mode");
        assert!(ends_well(&with(forbidden, "true")).expect("a start"));
        for errno in [Errno::ACCESS, Errno::PERM, Errno::NOSYS] {
            let guard = Guard::of(program("true"), |_| Err(errno.into())).expect("a guard");
            assert!(ends_well(&guard).expect("a start"));
        }
        for errno in [Errno::NOMEM, Errno::NOSPC, Errno::MFILE, Errno::IO] {
            let guard = Guard::of(program("true"), |_| Err(errno.into()));
            let error = guard.err().and_then(|error| error.raw_os_error());
            assert_eq!(error, Some(errno.raw_os_error()));
        }
    }

    #[test]
    fn a_guard_that_is_missing_or_no_file_is_told_by_its_name() {
        for name in ["no-such-guard", "."] {
            let why = Guard::beside_bach(name).err().expect("no guard");
            let told = format!("`{name}` beside bach {TAKEN_AT_THE_START}: ");
            assert!(why.starts_with(&told), "{why}");
        }
    }

    #[test]
    fn nobody_can_change_the_copy() {
        let mut copy = copy("true");
        let length = copy.metadata().expect("a length").len();
        assert_eq!(length, program("true").metadata().expect("a length").len());
        assert!(copy.write_all(b"other").is_err());
        assert!(copy.set_len(0).is_err() && copy.set_len(length + 1).is_err());
        let more = fcntl_add_seals(&copy, SealFlags::FUTURE_WRITE);
        assert_eq!(more, Err(Errno::PERM));
    }

    #[test]
    fn a_file_that_is_too_large_is_not_copied() {
        for (length, limit) in [(MOST, None), (MOST, Some(MOST + 1)), (4_096, Some(4_096))] {
            assert!(fits(length, limit).is_ok(), "{length} {limit:?}");
        }
        for (length, limit) in [(MOST + 1, None), (4_097, Some(4_096)), (1, Some(0))] {
            assert!(fits(length, limit).is_err(), "{length} {limit:?}");
        }
    }
}

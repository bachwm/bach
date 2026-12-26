mod account;
mod answer;
mod check;
mod lines;
mod login;
mod look;
mod pam;
mod rules;
mod serve;
mod service;
mod words;

use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use rustix::stdio::dup2_stdin;
use rustix::thread::set_name;

use login::greetd::Greetd;

const NAME: &str = "bach-guard";
const SERVICE: &str = "bach-lock";
const LANGUAGE: [&str; 4] = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"];

pub fn run() -> ExitCode {
    let _ = set_name(c"bach-guard");
    let words: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--check", service] => check::one(service),
        ["--look"] => look::once(SERVICE),
        ["--login", "--text"] => login::text::once(),
        ["--try", name] => login::tried::once(name, login::tried::SERVICE),
        [
            "--try",
            name,
            service @ (login::tried::SERVICE | login::tried::NEXT),
        ] => login::tried::once(name, service),
        [login::begin::BEGIN, note, ref what @ ..] => login::begin::begins(note, what),
        [login::begin::BEGUN, note, ref what @ ..] => login::begin::begun(note, what),
        ["--login"] => ended(line_to_bach().and_then(login::drawn::guards)),
        ["--lock"] => ended(guards_the_lock(&checker)),
        _ => {
            let _ = writeln!(
                io::stderr(),
                "bach-guard has passwords checked for Bach's lock and login and is started by Bach and by greetd. usage: bach-guard --lock | --check SERVICE | --look | --login [--text] | --try NAME [SERVICE] | --begin NOTE shell|session ID"
            );
            ExitCode::from(2)
        }
    }
}

fn ended(guarded: io::Result<()>) -> ExitCode {
    match guarded {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "bach-guard: {error}");
            ExitCode::FAILURE
        }
    }
}

pub fn guards_the_lock(checker: &dyn Fn() -> Command) -> io::Result<()> {
    serve::guards(line_to_bach()?, checker)
}

pub fn guards_a_staged_login(greetd: UnixStream, keeps_in: &Path) -> io::Result<()> {
    login::drawn::guards_with(line_to_bach()?, Greetd::over(greetd), keeps_in)
}

fn line_to_bach() -> io::Result<OwnedFd> {
    set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
    let bach = io::stdin().as_fd().try_clone_to_owned()?;
    dup2_stdin(File::open("/dev/null")?)?;
    Ok(bach)
}

fn checker() -> Command {
    let mut checker = Command::new("/proc/self/exe");
    let language = LANGUAGE
        .iter()
        .filter_map(|name| Some((name, std::env::var_os(name)?)));
    checker
        .arg0(NAME)
        .env_clear()
        .envs(language)
        .args(["--check", SERVICE]);
    checker
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::DirBuilderExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    pub struct Folder(PathBuf);

    impl Folder {
        pub fn new() -> Folder {
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("bach guard [{}-{next}]", std::process::id()));
            let mut folder = std::fs::DirBuilder::new();
            folder.mode(0o700).create(&path).expect("a new folder");
            Folder(path)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_checker_gets_the_language_and_nothing_else_of_the_environment() {
        let checker = super::checker();
        assert!(format!("{checker:?}").starts_with("env -i "));
        for (name, _) in checker.get_envs() {
            assert!(super::LANGUAGE.iter().any(|known| name == *known));
        }
    }
}

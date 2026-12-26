use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, ErrorKind, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use super::O_NONBLOCK;

const BACH: &str = "bach";
const STARTER: &str = "--starter";
const HELPERS: [&str; 2] = [STARTER, "--listener"];
const LOGIN: &str = "--login";
const REMOVED: &str = " (deleted)";
const IN_MEMORY: &str = "memfd:";
const PROGRAM: &[u8] = b"\x7fELF";
const BEGINS: u64 = 4;
const PROGRAM_LARGEST: u64 = 512 * 1024 * 1024;
const LIBRARIES: [&str; 2] = ["/usr/lib", "/usr/lib/security"];
const LOGIN_SCRIPT: &str = "bach-login-start";
const MANAGER: &str = "etc/systemd/system/display-manager.service";
const GREETD: &str = "greetd.service";
const GREETD_READS: [&str; 2] = ["etc/greetd/greetd.conf", "etc/greetd/config.toml"];
const PASSWORDS: [&str; 2] = ["etc/pam.d/bach-lock", "usr/lib/pam.d/bach-lock"];
const LIBRARY: &str = ".so";
const NAME_LONGEST: usize = 255;
const LEAVE: &str = "Log out of Bach and repeat the command from a console, which Ctrl+Alt+F3 opens at the login screen. Nothing was changed.";
const OTHER_LOGIN: &str = "Bach's login is the login of this computer, so Bach cannot be removed now. Turn another login on first, for example with `sudo systemctl enable --force gdm`, or turn this one off with `sudo systemctl disable greetd`. Nothing was changed.";

pub struct Places {
    pub proc: PathBuf,
    pub root: PathBuf,
    pub bach: PathBuf,
}

struct Session {
    number: u32,
    login: bool,
    starters: Vec<u32>,
}

struct Process {
    number: u32,
    parent: u32,
    words: Vec<String>,
}

impl Places {
    pub fn here() -> io::Result<Places> {
        Ok(Places {
            proc: PathBuf::from("/proc"),
            root: PathBuf::from("/"),
            bach: std::env::current_exe()?.with_file_name(BACH),
        })
    }

    pub fn may_go(&self, leaving: impl BufRead) -> Result<(), String> {
        self.keeps(leaving).unwrap_or_else(|why| {
            Err(format!(
                "Bach cannot tell whether a running session still needs what goes away: {why}. {LEAVE}"
            ))
        })
    }

    fn keeps(&self, leaving: impl BufRead) -> Result<Result<(), String>, String> {
        let mut gone = BTreeSet::new();
        let mut bach = false;
        for line in leaving.split(b'\n') {
            let line = line.map_err(|e| format!("the list of files cannot be read: {e}"))?;
            let path = Path::new("/").join(String::from_utf8_lossy(&line).as_ref());
            bach |= path == self.bach;
            if let Some(name) = library(&path) {
                gone.insert(name);
            }
        }
        if bach && self.is_the_login()? {
            return Ok(Err(OTHER_LOGIN.to_string()));
        }
        if !bach && gone.is_empty() {
            return Ok(Ok(()));
        }
        for session in self.sessions()?.iter().filter(|session| !session.login) {
            let number = session.number;
            if bach {
                return Ok(Err(format!(
                    "Bach is running (process {number}) and cannot be removed now. {LEAVE}"
                )));
            }
            if let Some((who, library)) = self.needs(session, &gone)? {
                return Ok(Err(format!(
                    "Bach is running (process {number}), and its {who} could not start again without {library}, which goes away. {LEAVE}"
                )));
            }
        }
        Ok(Ok(()))
    }

    fn is_the_login(&self) -> Result<bool, String> {
        let manager = self.root.join(MANAGER);
        let leads_to = match still_there(fs::read_link(&manager)) {
            Err(e) if e.kind() != ErrorKind::InvalidInput => {
                return Err(format!("{} cannot be read: {e}", manager.display()));
            }
            read => read.ok().flatten().unwrap_or_default(),
        };
        if !leads_to.ends_with(GREETD) {
            return Ok(false);
        }
        for path in GREETD_READS.map(|path| self.root.join(path)) {
            let text = still_there(fs::read_to_string(&path))
                .map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
            if let Some(text) = text {
                let mut lines = text
                    .lines()
                    .filter(|line| !line.trim_start().starts_with('#'));
                return Ok(lines.any(|line| line.contains(LOGIN_SCRIPT)));
            }
        }
        Ok(false)
    }

    fn sessions(&self) -> Result<Vec<Session>, String> {
        let unread = |e: io::Error| format!("{} cannot be read: {e}", self.proc.display());
        let mut running = Vec::new();
        for entry in fs::read_dir(&self.proc).map_err(unread)? {
            let name = entry.map_err(unread)?.file_name();
            let Some(number) = name.to_str().and_then(|name| name.parse().ok()) else {
                continue;
            };
            let told = still_there(self.process(number))
                .map_err(|e| format!("process {number} cannot be looked at: {e}"))?;
            running.extend(told.flatten());
        }
        let is = |process: &Process, flag: &str| process.words.iter().any(|word| word == flag);
        let mut sessions = Vec::new();
        for process in &running {
            if HELPERS.iter().any(|flag| is(process, flag)) {
                continue;
            }
            let starters = running
                .iter()
                .filter(|other| other.parent == process.number && is(other, STARTER))
                .map(|other| other.number)
                .collect();
            sessions.push(Session {
                number: process.number,
                login: is(process, LOGIN),
                starters,
            });
        }
        Ok(sessions)
    }

    fn process(&self, number: u32) -> io::Result<Option<Process>> {
        let folder = self.proc.join(number.to_string());
        let program = fs::read_link(folder.join("exe"))?;
        let program = program.to_string_lossy();
        let program = program.strip_suffix(REMOVED).unwrap_or(&program);
        if Path::new(program) != self.bach || !self.is_ours(&folder)? {
            return Ok(None);
        }
        let words = fs::read(folder.join("cmdline"))?
            .split(|byte| *byte == 0)
            .skip(1)
            .map(|word| String::from_utf8_lossy(word).into_owned())
            .collect();
        let status = fs::read_to_string(folder.join("status"))?;
        let parent = status
            .lines()
            .find_map(|line| line.strip_prefix("PPid:")?.trim().parse().ok())
            .ok_or_else(|| io::Error::other("it does not say who started it"))?;
        Ok(Some(Process {
            number,
            parent,
            words,
        }))
    }

    fn is_ours(&self, folder: &Path) -> io::Result<bool> {
        let (its, ours) = (
            fs::metadata(folder.join("root"))?,
            fs::metadata(&self.root)?,
        );
        Ok((its.dev(), its.ino()) == (ours.dev(), ours.ino()))
    }

    fn needs(
        &self,
        session: &Session,
        gone: &BTreeSet<String>,
    ) -> Result<Option<(String, String)>, String> {
        if session.starters.is_empty() {
            return Err(format!(
                "Bach is running (process {}) without the process that keeps its programs",
                session.number
            ));
        }
        let missed = |named: &[u8]| {
            let is_named = |name: &&String| {
                named.windows(name.len().saturating_add(1)).any(|part| {
                    part.strip_prefix(name.as_bytes())
                        .is_some_and(|next| next != b"." || !name.ends_with(LIBRARY))
                })
            };
            gone.iter().find(is_named).cloned()
        };
        for path in PASSWORDS.map(|path| self.root.join(path)) {
            let text = still_there(fs::read(&path))
                .map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
            if let Some(library) = missed(&libraries_named_in(&text.unwrap_or_default())) {
                return Ok(Some(("check of the password".to_string(), library)));
            }
        }
        for starter in &session.starters {
            let folder = self.proc.join(starter.to_string()).join("fd");
            let unread = |e: io::Error| {
                format!("the programs that process {starter} keeps cannot be read: {e}")
            };
            let mut programs = 0;
            for entry in fs::read_dir(&folder).map_err(unread)? {
                let path = entry.map_err(unread)?.path();
                let Some((who, named)) = kept(&path).map_err(unread)? else {
                    continue;
                };
                programs += 1;
                if let Some(library) = missed(&named) {
                    return Ok(Some((format!("`{who}`"), library)));
                }
            }
            if programs == 0 {
                return Err(format!("process {starter} keeps no program"));
            }
        }
        Ok(None)
    }
}

fn library(path: &Path) -> Option<String> {
    let folder = path.parent()?;
    let name = path.file_name()?.to_str()?;
    let known = LIBRARIES.iter().any(|known| folder == Path::new(known));
    (known && name.contains(LIBRARY)).then(|| name.to_string())
}

fn still_there<T>(read: io::Result<T>) -> io::Result<Option<T>> {
    const NO_SUCH_PROCESS: i32 = 3;
    match read {
        Ok(read) => Ok(Some(read)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) if e.raw_os_error() == Some(NO_SUCH_PROCESS) => Ok(None),
        Err(e) => Err(e),
    }
}

fn kept(path: &Path) -> io::Result<Option<(String, Vec<u8>)>> {
    if !fs::metadata(path)?.is_file() {
        return Ok(None);
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open(path)?;
    let mut program = Vec::new();
    (&file).take(BEGINS).read_to_end(&mut program)?;
    if program != PROGRAM {
        return Ok(None);
    }
    if file.metadata()?.len() > PROGRAM_LARGEST {
        return Err(io::Error::other("one is too large"));
    }
    file.read_to_end(&mut program)?;
    let who = fs::read_link(path)?;
    let who = who.to_string_lossy();
    let who = who.strip_suffix(REMOVED).unwrap_or(&who);
    let who = who.rsplit('/').next().unwrap_or(who);
    let who = who.strip_prefix(IN_MEMORY).unwrap_or(who).to_string();
    Ok(Some((who, libraries_named_in(&program))))
}

fn libraries_named_in(program: &[u8]) -> Vec<u8> {
    let mut named = Vec::new();
    for (at, part) in program.windows(LIBRARY.len()).enumerate() {
        if part == LIBRARY.as_bytes() {
            let from = at.saturating_sub(NAME_LONGEST);
            let to = program.len().min(at.saturating_add(NAME_LONGEST));
            named.extend_from_slice(program.get(from..to).unwrap_or_default());
            named.push(b'\n');
        }
    }
    named
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    const SEAT: &str = "usr/lib/libseat.so.1\n";

    struct Fake(Places, PathBuf);

    impl Fake {
        fn new(name: &str) -> Fake {
            let at = std::env::temp_dir().join(format!("bach-go-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&at);
            for folder in ["proc/self", "root/etc/pam.d", "elsewhere"] {
                fs::create_dir_all(at.join(folder)).unwrap();
            }
            fs::write(at.join("proc/uptime"), "1 1").unwrap();
            let places = Places {
                proc: at.join("proc"),
                root: at.join("root"),
                bach: PathBuf::from("/usr/bin/bach"),
            };
            Fake(places, at)
        }

        fn runs(&self, number: u32, parent: u32, exe: &str, words: &str) -> PathBuf {
            let folder = self.0.proc.join(number.to_string());
            fs::create_dir_all(folder.join("fd")).unwrap();
            symlink(exe, folder.join("exe")).unwrap();
            symlink(&self.0.root, folder.join("root")).unwrap();
            fs::write(folder.join("cmdline"), words.replace(' ', "\0") + "\0").unwrap();
            fs::write(
                folder.join("status"),
                format!("Name:\tbach\nPPid:\t{parent}\n"),
            )
            .unwrap();
            folder
        }

        fn keeps(&self, starter: &Path, name: &str, holds: &[u8]) {
            let file = self.1.join(name);
            fs::write(&file, holds).unwrap();
            let number = fs::read_dir(starter.join("fd")).unwrap().count();
            symlink(file, starter.join("fd").join(number.to_string())).unwrap();
        }

        fn session(&self, exe: &str) -> PathBuf {
            self.runs(10, 1, exe, "bach --tty");
            self.runs(12, 10, exe, "bach --listener");
            let starter = self.runs(11, 10, exe, "/usr/bin/bach --starter");
            symlink("/dev/null", starter.join("fd/0")).unwrap();
            self.keeps(&starter, "notes", b"libseat.so.1 in a text");
            self.keeps(
                &starter,
                "bach-wm",
                b"\x7fELF..\0libc.so.6\0libwayland-client.so.0libEGL",
            );
            self.keeps(&starter, "bach-guard", b"\x7fELF..\0libpam.so.0./etc\0");
            starter
        }

        fn says(&self, leaving: &str) -> String {
            self.0.may_go(leaving.as_bytes()).err().unwrap_or_default()
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.1);
        }
    }

    #[test]
    fn everything_may_go_while_no_installed_bach_runs() {
        let fake = Fake::new("none");
        fake.runs(5, 1, "/usr/bin/bash", "bash bach --tty");
        fake.runs(6, 1, "/home/me/bach/target/release/bach", "bach --tty");
        let elsewhere = fake.runs(7, 1, "/usr/bin/bach", "bach --tty");
        fs::remove_file(elsewhere.join("root")).unwrap();
        symlink(fake.1.join("elsewhere"), elsewhere.join("root")).unwrap();
        fs::create_dir(fake.0.proc.join("8")).unwrap();
        assert_eq!(fake.says(&format!("usr/bin/bach\n{SEAT}")), "");
    }

    #[test]
    fn a_running_session_keeps_bach_and_the_libraries_its_programs_name() {
        for exe in ["/usr/bin/bach", "/usr/bin/bach (deleted)"] {
            let fake = Fake::new("session");
            fake.session(exe);
            let said = fake.says("usr/bin/bach-crab\nusr/bin/bach\n");
            assert!(said.starts_with("Bach is running (process 10)"), "{said}");
            assert!(said.contains("cannot be removed now"), "{said}");
            for (library, who) in [
                ("libpam.so.0", "bach-guard"),
                ("libwayland-client.so.0", "bach-wm"),
            ] {
                let said = fake.says(&format!("{SEAT}usr/lib/{library}\n"));
                let expected =
                    format!("its `{who}` could not start again without {library}, which goes away");
                assert!(said.contains(&expected), "{said}");
                assert!(said.contains("Log out of Bach"), "{said}");
            }
            for fine in [
                "",
                SEAT,
                "usr/lib/libpam.so\n",
                "usr/lib/libpam.so.0.85.1\n",
                "usr/lib/firefox/libpam.so.0\n",
                "usr/share/bach/icons/libpam.so.0\n",
                "usr/bin/bach-crab\n",
            ] {
                assert_eq!(fake.says(fine), "", "{fine}");
            }
        }
    }

    #[test]
    fn what_checks_the_password_stays_too() {
        let fake = Fake::new("password");
        fake.session("/usr/bin/bach");
        fs::write(
            fake.0.root.join("etc/pam.d/bach-lock"),
            "auth required pam_unix.so\n",
        )
        .unwrap();
        let said = fake.says("usr/lib/security/pam_unix.so\n");
        assert!(said.contains("its check of the password"), "{said}");
        assert_eq!(fake.says("usr/lib/security/pam_time.so\n"), "");
    }

    #[test]
    fn what_cannot_be_found_out_is_a_no() {
        let fake = Fake::new("unknown");
        let starter = fake.session("/usr/bin/bach");
        let refuses = |why: &str| {
            let said = fake.says(SEAT);
            assert!(said.starts_with("Bach cannot tell"), "{said}");
            assert!(said.contains(why), "{said}");
            assert_eq!(fake.says("usr/share/doc/some.txt\n"), "");
        };
        symlink(fake.1.join("lost"), starter.join("fd/9")).unwrap();
        refuses("process 11 keeps cannot be read");
        fs::remove_dir_all(starter.join("fd")).unwrap();
        fs::create_dir(starter.join("fd")).unwrap();
        refuses("process 11 keeps no program");
        fs::remove_dir_all(&starter).unwrap();
        refuses("without the process that keeps its programs");
        fs::write(fake.0.proc.join("10/status"), "").unwrap();
        refuses("process 10 cannot be looked at");
        fs::remove_dir_all(&fake.0.proc).unwrap();
        refuses("cannot be read");
    }

    #[test]
    fn bach_stays_while_its_login_is_the_one_of_the_computer() {
        let fake = Fake::new("greets");
        let gone = "usr/bin/bach\nusr/bin/bach-login-start\n";
        for folder in ["etc/systemd/system", "etc/greetd"] {
            fs::create_dir_all(fake.0.root.join(folder)).unwrap();
        }
        let manager = fake.0.root.join(MANAGER);
        let shows = |unit: &str| {
            let _ = fs::remove_file(&manager);
            symlink(format!("/usr/lib/systemd/system/{unit}"), &manager).unwrap();
        };
        let [first, second] = GREETD_READS.map(|path| fake.0.root.join(path));
        assert_eq!(fake.says(gone), "");
        shows("greetd.service");
        assert_eq!(fake.says(gone), "");
        fs::write(&second, "command = \"/usr/bin/bach-login-start --text\"").unwrap();
        assert_eq!(fake.says(gone), OTHER_LOGIN);
        assert_eq!(fake.says("usr/bin/bach-login\nusr/bin/greetd\n"), "");
        let other = "# command = \"/usr/bin/bach-login-start\"\ncommand = \"tuigreet\"";
        fs::write(&first, other).unwrap();
        assert_eq!(fake.says(gone), "");
        fs::remove_file(&first).unwrap();
        shows("gdm.service");
        assert_eq!(fake.says(gone), "");
        shows("greetd.service");
        fs::remove_file(&second).unwrap();
        fs::create_dir(&second).unwrap();
        assert!(fake.says(gone).contains("config.toml cannot be read"));
        fs::remove_file(&manager).unwrap();
        fs::write(&manager, "a file and no link").unwrap();
        assert_eq!(fake.says(gone), "");
        let folder = manager.parent().unwrap();
        fs::remove_dir_all(folder).unwrap();
        fs::write(folder, "no folder").unwrap();
        assert!(
            fake.says(gone)
                .contains("display-manager.service cannot be read")
        );
    }

    #[test]
    fn a_login_screen_keeps_nothing_since_its_next_start_takes_the_new_files() {
        let fake = Fake::new("login");
        fake.runs(20, 1, "/usr/bin/bach", "bach --login");
        fake.runs(21, 20, "/usr/bin/bach", "bach --starter");
        assert_eq!(fake.says("usr/bin/bach\nusr/lib/libpam.so.0\n"), "");
    }
}

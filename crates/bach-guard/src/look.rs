use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rustix::fs::{Access, access};
use rustix::net::{SendFlags, send};
use rustix::process::getuid;
use rustix::stdio::dup2_stdin;

use crate::account::{self, Password};
use crate::answer::{TEXTS, shown};
use crate::check::{Asked, alone, nothing, pam_says};
use crate::pam;

const MAPPED: &str = "/proc/self/maps";
const UNIX: &str = "pam_unix.so";
const HELPER: &[u8] = b"/unix_chkpwd";
const PUT_IN_BY_PAM: &str = "$ISA";
const LARGEST_MODULE: u64 = 16 * 1024 * 1024;
const MAY_REFUSE: &str = "so the right password may be refused";

pub fn once(service: &str) -> ExitCode {
    let told = alone(io::stdin()).and_then(|line| {
        dup2_stdin(nothing()?)?;
        tells(&line, looks(service))
    });
    match told {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

struct Seen {
    troubles: Vec<String>,
    password: Password,
}

fn tells(line: &File, seen: Result<Seen, String>) -> io::Result<()> {
    let words = match seen {
        Err(why) => vec![format!("unable {}", shown(&why))],
        Ok(Seen { troubles, password }) => {
            let troubles = troubles.iter().take(TEXTS);
            let troubles = troubles.map(|trouble| format!("trouble {}", shown(trouble)));
            let password = match password {
                Password::Set => "password".to_string(),
                Password::Missing(why) => format!("no-password {}", shown(why)),
                Password::Unknown(why) => format!("password-unknown {}", shown(&why)),
            };
            troubles.chain([password, "ready".to_string()]).collect()
        }
    };
    for word in words {
        send(line, word.as_bytes(), SendFlags::NOSIGNAL)?;
    }
    Ok(())
}

fn looks(service: &str) -> Result<Seen, String> {
    let asked = Asked::about(service)?;
    let mapped = pam::while_open(&asked.service, &asked.user, mapped);
    let mapped = mapped.map_err(|why| pam_says(&why))?;
    let user = getuid();
    Ok(Seen {
        troubles: troubles(&asked.needs, mapped, user.is_root()),
        password: account::password_of(asked.user.as_bytes(), user.as_raw()),
    })
}

fn mapped() -> io::Result<BTreeSet<PathBuf>> {
    let maps = fs::read(MAPPED)?;
    let maps = String::from_utf8_lossy(&maps);
    let paths = maps
        .lines()
        .filter_map(|line| line.find('/').map(|at| line.split_at(at).1));
    let paths = paths.map(|path| path.strip_suffix(" (deleted)").unwrap_or(path));
    Ok(paths.map(PathBuf::from).collect())
}

fn troubles(needs: &[String], mapped: io::Result<BTreeSet<PathBuf>>, is_root: bool) -> Vec<String> {
    let mapped = match mapped {
        Ok(mapped) => mapped,
        Err(error) => return vec![format!("cannot see what PAM has loaded: {error}")],
    };
    let mut troubles = Vec::new();
    let mut unix = None;
    for module in needs {
        match loaded(module, &mapped) {
            Some(file) if file.ends_with(UNIX) => unix = Some(file),
            Some(_) => {}
            None => troubles.push(format!("PAM cannot load `{module}`, {MAY_REFUSE}")),
        }
    }
    if let Some(unix) = unix.filter(|_| !is_root) {
        troubles.extend(helper_of(&unix).and_then(|helper| cannot_start(&helper)));
    }
    troubles
}

fn loaded(module: &str, mapped: &BTreeSet<PathBuf>) -> Option<PathBuf> {
    let named = Path::new(module);
    if module.contains(PUT_IN_BY_PAM) {
        let mut mapped = mapped.iter();
        return mapped
            .find(|path| path.file_name() == named.file_name())
            .cloned();
    }
    let folders: BTreeSet<&Path> = mapped.iter().filter_map(|path| path.parent()).collect();
    let mut files = folders
        .iter()
        .filter_map(|folder| fs::canonicalize(folder.join(named)).ok());
    files.find(|file| mapped.contains(file))
}

fn helper_of(module: &Path) -> Option<PathBuf> {
    let mut bytes = Vec::new();
    let file = File::open(module).ok()?;
    file.take(LARGEST_MODULE).read_to_end(&mut bytes).ok()?;
    helper_in(&bytes)
}

fn helper_in(module: &[u8]) -> Option<PathBuf> {
    let mut texts = module.split(|byte| *byte == 0);
    let text = texts.find(|text| text.ends_with(HELPER))?;
    let path = text.rsplit(|byte| !byte.is_ascii_graphic()).next()?;
    let begins = path.iter().position(|byte| *byte == b'/')?;
    let path = std::str::from_utf8(path.get(begins..)?).ok()?;
    Some(PathBuf::from(path))
}

fn cannot_start(helper: &Path) -> Option<String> {
    let error = access(helper, Access::EXEC_OK).err()?;
    Some(format!(
        "PAM's helper {} cannot be started ({error}), {MAY_REFUSE}",
        helper.display()
    ))
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;
    use std::fs::Permissions;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use rustix::net::{AddressFamily, RecvFlags, SocketFlags, SocketType, recv, socketpair};

    use super::*;
    use crate::service::checks_by_itself;
    use crate::tests::Folder;

    const OURS: &str = include_str!("../../../share/pam.d/bach-lock");

    const NONE: [&str; 0] = [];

    fn opened(lines: &str) -> (Vec<String>, BTreeSet<PathBuf>) {
        let folder = Folder::new();
        let file = folder.path().join("bach-test");
        fs::write(&file, lines).expect("a service file");
        fs::set_permissions(&file, Permissions::from_mode(0o644)).expect("its rights");
        let owner = getuid().as_raw();
        let needs = checks_by_itself(&[folder.path()], "bach-test", owner).expect("a check");
        let path = folder.path().to_str().expect("a path that is text");
        let path = CString::new(path).expect("no zero byte");
        let mapped = pam::while_open_in(&path, c"bach-test", mapped)
            .expect("PAM reads the file")
            .expect("the list of what is loaded");
        (needs, mapped)
    }

    fn seen(lines: &str) -> Vec<String> {
        let (needs, mapped) = opened(lines);
        troubles(&needs, Ok(mapped), false)
    }

    fn refuses(module: &str) -> String {
        format!("PAM cannot load `{module}`, so the right password may be refused")
    }

    fn whole(name: &str) -> String {
        let (_, mapped) = opened("auth required pam_deny.so\n");
        let deny = mapped.iter().find(|path| path.ends_with("pam_deny.so"));
        let deny = deny.expect("a module that is always there");
        deny.with_file_name(name).display().to_string()
    }

    #[test]
    fn a_module_that_pam_cannot_load_is_told() {
        let lacks = "pam_that_is_not_there.so";
        assert_eq!(seen("auth required pam_deny.so\n"), NONE);
        assert_eq!(
            seen(&format!(
                "auth required {lacks}\nauth required pam_deny.so\n"
            )),
            [refuses(lacks)]
        );
        let there = whole("pam_deny.so");
        assert_eq!(seen(&format!("auth required {there}\n")), NONE);
        let lacks = whole("pam_nor_this.so");
        assert_eq!(seen(&format!("auth required {lacks}\n")), [refuses(&lacks)]);
    }

    #[test]
    fn a_whole_path_is_that_file_and_no_other_one_of_its_name() {
        let lacks = "/there/is/no/pam_deny.so";
        let by_another = format!("auth required {lacks}\naccount required pam_deny.so\n");
        assert_eq!(seen(&by_another), [refuses(lacks)]);
    }

    #[test]
    fn the_helper_is_looked_for_only_where_pam_unix_checks_the_password() {
        let folder = Folder::new();
        let unix = folder.path().join(UNIX);
        fs::write(&unix, b"\0/there/is/no/unix_chkpwd\0").expect("a module");
        let other = folder.path().join("pam_other.so");
        fs::write(&other, "").expect("another module");
        let told = |needs: &[&Path], is_root: bool| {
            let needs: Vec<String> = needs
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            let mapped = BTreeSet::from([unix.clone(), other.clone()]);
            troubles(&needs, Ok(mapped), is_root)
        };
        assert_eq!(told(&[&other], false), NONE);
        assert_eq!(told(&[&other, &unix], true), NONE);
        let [trouble] = &told(&[&unix, &other], false)[..] else {
            panic!("one trouble");
        };
        assert!(
            trouble.contains("/there/is/no/unix_chkpwd cannot be started"),
            "{trouble}"
        );
        for more in ["account required pam_unix.so", "auth optional pam_unix.so"] {
            let (needs, mapped) = opened(&format!("auth required pam_deny.so\n{more}\n"));
            assert_eq!(needs, ["pam_deny.so"], "{more}");
            assert!(loaded(UNIX, &mapped).is_some(), "{more}");
        }
    }

    #[test]
    fn a_module_that_goes_by_another_name_is_found() {
        let folder = Folder::new();
        let [module, link, other] =
            ["pam_own.so", "pam_own_auth.so", "pam_other.so"].map(|name| folder.path().join(name));
        fs::write(&module, "").expect("a module");
        fs::write(&other, "").expect("another module");
        symlink(&module, &link).expect("a link");
        let mapped = BTreeSet::from([module.clone()]);

        let by_link = link.to_str().expect("a path that is text");
        let put_in_by_pam = "/there/$ISA/pam_own.so";
        for name in ["pam_own.so", "pam_own_auth.so", by_link, put_in_by_pam] {
            assert_eq!(loaded(name, &mapped).as_ref(), Some(&module), "{name}");
        }
        for name in ["pam_other.so", "/there/$ISA/pam_other.so"] {
            assert_eq!(loaded(name, &mapped), None, "{name}");
        }
    }

    #[test]
    fn our_service_file_finds_all_it_needs_here() {
        assert_eq!(seen(OURS), NONE);
        let (needs, mapped) = opened(OURS);
        assert_eq!(needs, ["pam_faillock.so", "pam_unix.so", "pam_deny.so"]);
        let unix = loaded(UNIX, &mapped).expect("the module");
        let helper = helper_of(&unix).expect("the path of its helper");
        assert!(helper.is_absolute() && helper.is_file(), "{helper:?}");
        assert_eq!(cannot_start(&helper), None);
    }

    #[test]
    fn the_helper_is_the_path_that_the_module_holds() {
        for (bytes, helper) in [
            (
                &b"\0/usr/sbin/unix_chkpwd\0"[..],
                Some("/usr/sbin/unix_chkpwd"),
            ),
            (
                b"\x7f\x01x/usr/bin/unix_chkpwd\0",
                Some("/usr/bin/unix_chkpwd"),
            ),
            (
                b"unix_chkpwd ended\0\x02/run/a/unix_chkpwd\0/b/unix_chkpwd\0",
                Some("/run/a/unix_chkpwd"),
            ),
            (b"\0unix_chkpwd\0/usr/bin/unix_chkpwd2\0", None),
            (b"", None),
        ] {
            assert_eq!(helper_in(bytes), helper.map(PathBuf::from));
        }
        let missing = cannot_start(Path::new("/there/is/no/unix_chkpwd")).expect("a trouble");
        assert!(missing.starts_with("PAM's helper /there/is/no/unix_chkpwd cannot be started"));
        assert!(cannot_start(Path::new("/etc/passwd")).is_some());
    }

    #[test]
    fn a_look_that_cannot_see_what_is_loaded_says_so() {
        let refused = io::Error::from(io::ErrorKind::PermissionDenied);
        let told = troubles(&[UNIX.to_string()], Err(refused), false);
        assert_eq!(told, ["cannot see what PAM has loaded: permission denied"]);
    }

    fn told(troubles: &[&str], password: Password) -> Vec<String> {
        said(Ok(Seen {
            troubles: troubles.iter().map(|trouble| trouble.to_string()).collect(),
            password,
        }))
    }

    fn said(seen: Result<Seen, String>) -> Vec<String> {
        let kind = (AddressFamily::UNIX, SocketType::SEQPACKET);
        let (bach, line) = socketpair(kind.0, kind.1, SocketFlags::CLOEXEC, None).expect("a line");
        tells(&File::from(line), seen).expect("said");
        let mut words = Vec::new();
        loop {
            let mut bytes = [0; 2_048];
            let (came, _) = recv(&bach, &mut bytes[..], RecvFlags::empty()).expect("a word");
            if came == 0 {
                return words;
            }
            words.push(String::from_utf8(bytes[..came].to_vec()).expect("a text"));
        }
    }

    #[test]
    fn bach_hears_at_most_eight_troubles_and_of_the_password_and_then_ready_or_only_why_not() {
        assert_eq!(told(&[], Password::Set), ["password", "ready"]);
        assert_eq!(
            told(&["one\ntwo"], Password::Missing("none\nhere")),
            ["trouble one two", "no-password none here", "ready"]
        );
        let not_known = Password::Unknown("y".repeat(900));
        let many = told(&["x".repeat(900).as_str(); 12], not_known);
        assert_eq!(many.len(), TEXTS + 2);
        assert!(many[TEXTS].starts_with("password-unknown y"), "{many:?}");
        assert_eq!(many.last().map(String::as_str), Some("ready"));
        assert!(many.iter().all(|word| word.len() <= 217), "{many:?}");
        assert_eq!(said(Err("no file".to_string())), ["unable no file"]);
    }
}

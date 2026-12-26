use std::fs::File;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use rustix::fs::{Mode, OFlags, open};

pub const FOLDERS: [&str; 2] = ["/etc/pam.d", "/usr/lib/pam.d"];
pub const ROOT: u32 = 0;
const LARGEST: u64 = 64 * 1024;
pub const OTHERS_MAY_WRITE: u32 = 0o022;

pub fn is_a_name(service: &str) -> bool {
    let letter = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    (1..=64).contains(&service.len()) && service.bytes().all(letter) && !service.starts_with('-')
}

pub fn checks_by_itself(
    folders: &[&Path],
    service: &str,
    owner: u32,
) -> Result<Vec<String>, String> {
    for folder in folders {
        let path = folder.join(service);
        let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let file = match open(&path, flags, Mode::empty()) {
            Ok(file) => File::from(file),
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
        };
        return checks(&file, owner).map_err(|why| format!("{} {why}", path.display()));
    }
    Err(format!("there is no service file `{service}` for PAM"))
}

fn checks(file: &File, owner: u32) -> Result<Vec<String>, String> {
    let unread = |error: std::io::Error| format!("cannot be read: {error}");
    let about = file.metadata().map_err(unread)?;
    if !about.is_file() {
        return Err("is not a file".to_string());
    }
    if about.uid() != owner {
        return Err("does not belong to root".to_string());
    }
    if about.mode() & OTHERS_MAY_WRITE != 0 {
        return Err("can be changed by others than root".to_string());
    }
    let mut text = Vec::new();
    file.take(LARGEST + 1)
        .read_to_end(&mut text)
        .map_err(unread)?;
    if text.len() as u64 > LARGEST {
        return Err("is too large".to_string());
    }
    needs(&String::from_utf8_lossy(&text))
        .ok_or_else(|| "names no module that checks who somebody is".to_string())
}

fn needs(text: &str) -> Option<Vec<String>> {
    let mut needed: Option<Vec<String>> = None;
    let mut whole = String::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if let Some(begun) = line.strip_suffix('\\') {
            whole.push_str(begun);
            whole.push(' ');
        } else if !line.is_empty() {
            whole.push_str(line);
            if let Some((control, module)) = check_in(&whole) {
                let needed = needed.get_or_insert_default();
                let may_fail = control.eq_ignore_ascii_case("optional");
                if !may_fail && !needed.iter().any(|known| known == module) {
                    needed.push(module.to_string());
                }
            }
            whole.clear();
        }
    }
    needed
}

fn check_in(line: &str) -> Option<(&str, &str)> {
    let (kind, rest) = line.trim_start().split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    let (control, module) = if rest.starts_with('[') {
        rest.split_once(']').unwrap_or((rest, ""))
    } else {
        rest.split_once(char::is_whitespace).unwrap_or((rest, ""))
    };
    let module = module.split_whitespace().next()?;
    let is_a_file = ["include", "substack"]
        .iter()
        .any(|word| control.eq_ignore_ascii_case(word));
    (kind.eq_ignore_ascii_case("auth") && !is_a_file).then_some((control, module))
}

#[cfg(test)]
mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::{PermissionsExt, symlink};

    use rustix::process::getuid;

    use super::*;
    use crate::tests::Folder;

    const OURS: &str = include_str!("../../../share/pam.d/bach-lock");

    fn put(folder: &Folder, text: &str) {
        let path = folder.path().join("bach-lock");
        fs::write(&path, text).expect("a service file");
        fs::set_permissions(&path, Permissions::from_mode(0o644)).expect("its rights");
    }

    fn checks_in(folders: &[&Folder]) -> Result<Vec<String>, String> {
        let folders: Vec<&Path> = folders.iter().map(|folder| folder.path()).collect();
        checks_by_itself(&folders, "bach-lock", getuid().as_raw())
    }

    fn refused(folder: &Folder, why: &str) {
        let answer = checks_in(&[folder]).expect_err("a file that is not good enough");
        assert!(answer.contains(why), "{answer}");
    }

    #[test]
    fn our_own_service_file_is_good_in_either_folder() {
        let needed = ["pam_faillock.so", "pam_unix.so", "pam_deny.so"].map(str::to_string);
        let [first, second] = [Folder::new(), Folder::new()];
        put(&second, OURS);
        assert_eq!(checks_in(&[&first, &second]), Ok(needed.to_vec()));
        put(&first, OURS);
        assert_eq!(checks_in(&[&first, &second]), Ok(needed.to_vec()));
    }

    #[test]
    fn the_first_file_counts_also_when_the_second_would_be_good() {
        let [first, second] = [Folder::new(), Folder::new()];
        put(&first, "account required pam_unix.so\n");
        put(&second, OURS);
        assert!(checks_in(&[&first, &second]).is_err());
    }

    #[test]
    fn a_file_that_is_missing_or_cannot_be_read_is_not_good() {
        let folder = Folder::new();
        refused(&folder, "there is no service file `bach-lock`");
        let path = folder.path().join("bach-lock");
        symlink(&path, &path).expect("a link to itself");
        refused(&folder, "cannot read");
        fs::remove_file(&path).expect("the link");
        fs::create_dir(&path).expect("a folder of that name");
        refused(&folder, "is not a file");
    }

    #[test]
    fn a_file_that_others_can_change_is_not_good() {
        let folder = Folder::new();
        put(&folder, OURS);
        for rights in [0o664, 0o646, 0o666] {
            fs::set_permissions(
                folder.path().join("bach-lock"),
                Permissions::from_mode(rights),
            )
            .expect("its rights");
            refused(&folder, "can be changed by others");
        }
        put(&folder, OURS);
        let another = getuid().as_raw() + 1;
        let answer = checks_by_itself(&[folder.path()], "bach-lock", another);
        assert!(
            answer
                .expect_err("another owner")
                .contains("belong to root")
        );
    }

    #[test]
    fn a_file_without_a_check_of_its_own_is_not_good() {
        let folder = Folder::new();
        for text in [
            "",
            "# auth required pam_unix.so\n",
            "account required pam_unix.so\nsession required pam_unix.so\n",
            "auth include system-auth\nauth\tsubstack\tsystem-auth\n",
            "auth INCLUDE system-auth\n",
            "@include common-auth\n",
            "-auth required pam_unix.so\n",
            "auth required\n",
            "auth [success=ok default=die]\n",
            "auth [success=ok default=die pam_unix.so\n",
            "account required pam_unix.so \\\nauth required pam_unix.so\n",
            "account required pam_unix.so \\  \n# more\n\nauth required pam_unix.so\n",
        ] {
            put(&folder, text);
            refused(&folder, "names no module");
        }
        put(&folder, &format!("{OURS}{}", "# more\n".repeat(10_000)));
        refused(&folder, "is too large");
    }

    #[test]
    fn a_check_is_found_however_it_is_written() {
        let folder = Folder::new();
        for text in [
            "auth required pam_unix.so",
            "  AUTH\t[success=1 default=ignore]pam_unix.so nullok # ours\n",
            "auth \\\n  required \\\n  pam_unix.so\n",
            "# a note \\\nauth required pam_unix.so\n",
            "account include system-auth\nauth required pam_unix.so\n",
        ] {
            put(&folder, text);
            let needed = vec!["pam_unix.so".to_string()];
            assert_eq!(checks_in(&[&folder]), Ok(needed), "{text:?}");
        }
    }

    #[test]
    fn a_module_that_may_fail_is_a_check_and_not_needed() {
        let folder = Folder::new();
        put(&folder, "auth optional pam_echo.so file=/etc/motd\n");
        assert_eq!(checks_in(&[&folder]), Ok(Vec::new()));
        put(
            &folder,
            "auth OPTIONAL pam_echo.so\nauth sufficient /opt/pam_own.so debug\n",
        );
        assert_eq!(
            checks_in(&[&folder]),
            Ok(vec!["/opt/pam_own.so".to_string()])
        );
    }

    #[test]
    fn a_service_has_a_plain_name() {
        for good in ["bach-lock", "bach-lock-finger", "bach2"] {
            assert!(is_a_name(good), "{good}");
        }
        for bad in [
            "",
            "-x",
            "../shadow",
            "a/b",
            ".",
            "Bach",
            "bach lock",
            &"x".repeat(65),
        ] {
            assert!(!is_a_name(bad), "{bad:?}");
        }
    }
}

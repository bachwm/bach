use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use bach_config::login::{self, Login};
use bach_config::{MAX_BYTES, Settings};
use rustix::fs::OFlags;

use super::{all_of, mistakes, opened, without_names};

pub const FILE: &str = "/etc/bach/login.kdl";
pub const OWNER: u32 = 0;
const OTHERS_WRITE: u32 = 0o022;

pub struct Loaded {
    pub login: Login,
    pub notes: Vec<String>,
}

impl Loaded {
    fn in_doubt(why: String) -> Loaded {
        Loaded {
            login: Login::in_doubt(),
            notes: vec![format!(
                "{why}; using the built-in settings, and nobody's name is kept or shown"
            )],
        }
    }
}

pub fn start(path: &'static Path, owner: u32, patience: Duration) -> Loaded {
    within(patience, move || load(path, owner))
}

fn within(patience: Duration, load: impl FnOnce() -> Loaded + Send + 'static) -> Loaded {
    let (tell, loaded) = mpsc::sync_channel::<Loaded>(1);
    let reader = std::thread::Builder::new()
        .name("bach-settings".to_string())
        .spawn(move || {
            let _ = tell.send(load());
        });
    if let Err(error) = reader {
        return Loaded::in_doubt(format!(
            "cannot start the thread that reads the settings ({error})"
        ));
    }
    loaded.recv_timeout(patience).unwrap_or_else(|_| {
        let seconds = patience.as_secs();
        Loaded::in_doubt(format!(
            "the settings were not read within {seconds} seconds"
        ))
    })
}

pub fn told(settings: &Settings, notes: usize) -> Vec<(&'static str, String)> {
    let without_names = without_names(settings);
    vec![(
        "settings",
        format!("{without_names} for the login; {notes} notes while loading, printed only"),
    )]
}

pub fn load(path: &Path, owner: u32) -> Loaded {
    let shown = path.display();
    let bytes = match slurp_of(path, owner) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            return Loaded {
                login: Login::default(),
                notes: vec![format!(
                    "there is no settings file at {shown}; using the built-in settings"
                )],
            };
        }
        Err(error) => {
            return Loaded::in_doubt(format!("cannot use the settings file {shown}: {error}"));
        }
    };
    let (login, errors) = login::read(&bytes);
    let notes = match errors.is_empty() {
        true => vec![format!("using the settings file {shown}")],
        false => mistakes(&shown.to_string(), &errors),
    };
    Loaded { login, notes }
}

fn slurp_of(path: &Path, owner: u32) -> io::Result<Option<Vec<u8>>> {
    let Some(file) = opened(path, OFlags::NONBLOCK)? else {
        return is_absent(path)?.then_some(None).ok_or_else(|| {
            io::Error::other("it is a link, or lies behind one, that leads nowhere")
        });
    };
    let found = file.metadata()?;
    if found.uid() != owner || found.mode() & OTHERS_WRITE != 0 {
        let why = "it must belong to root, and nobody else may be able to write it";
        return Err(io::Error::other(why));
    }
    all_of(file, MAX_BYTES).map(Some)
}

fn is_absent(path: &Path) -> io::Result<bool> {
    for part in path.ancestors() {
        match part.symlink_metadata() {
            Ok(_) => return Ok(part != path && part.metadata().is_ok()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;

    use rustix::process::geteuid;

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let name = format!("bach-login-settings-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            fs::create_dir_all(&folder).unwrap();
            Folder(folder)
        }

        fn holds(&self, text: &str, mode: u32) -> PathBuf {
            let file = self.0.join("login.kdl");
            fs::write(&file, text).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
            file
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn me() -> u32 {
        geteuid().as_raw()
    }

    #[test]
    fn the_file_counts_and_a_missing_one_means_the_built_in_settings() {
        let folder = Folder::new("counts");
        let missing = load(&folder.0.join("login.kdl"), me());
        assert_eq!(missing.login, Login::default());
        assert!(missing.login.shows_last_name);
        let text = "version 1\nlogin { program \"my-login\"; }\n";
        let read = load(&folder.holds(text, 0o644), me());
        assert_eq!(read.login.program.unwrap().program, "my-login");
        assert_eq!(read.notes.len(), 1);
    }

    #[test]
    fn a_file_that_somebody_else_could_have_written_names_no_program() {
        let folder = Folder::new("others");
        let text = "version 1\nlogin { program \"my-login\"; }\n";
        for mode in [0o664, 0o646, 0o666] {
            let read = load(&folder.holds(text, mode), me());
            assert_eq!(read.login, Login::in_doubt(), "{mode:o}");
            assert!(read.notes[0].contains("must belong to root"));
        }
        let read = load(&folder.holds(text, 0o644), me() + 1);
        assert_eq!(read.login, Login::in_doubt());
    }

    #[test]
    fn a_file_that_is_there_and_leads_nowhere_is_in_doubt_and_not_missing() {
        let folder = Folder::new("nowhere");
        let file = folder.0.join("login.kdl");
        symlink(folder.0.join("rolled-back.kdl"), &file).unwrap();
        let behind = folder.0.join("etc");
        symlink(folder.0.join("no-etc"), &behind).unwrap();
        for lost in [
            file,
            behind.join("login.kdl"),
            behind.join("bach/login.kdl"),
        ] {
            let read = load(&lost, me());
            assert_eq!(read.login, Login::in_doubt(), "{}", lost.display());
            assert!(read.notes[0].contains("leads nowhere"), "{:?}", read.notes);
        }
        for missing in ["other.kdl", "no-folder/login.kdl"] {
            let read = load(&folder.0.join(missing), me());
            assert_eq!(read.login, Login::default(), "{missing}");
        }
    }

    #[test]
    fn a_mistake_is_named_with_its_line_and_the_rest_counts() {
        let folder = Folder::new("mistake");
        let text = "version 1\nlogin { show-last-name no; }\nscreens-off-after-minutes soon\n";
        let read = load(&folder.holds(text, 0o600), me());
        assert!(!read.login.shows_last_name);
        assert!(read.notes[0].contains("login.kdl:3"), "{:?}", read.notes);
    }

    #[test]
    fn a_file_that_cannot_be_read_in_time_holds_nothing_up() {
        let read = within(Duration::from_millis(20), || {
            std::thread::sleep(Duration::from_secs(1));
            Loaded::in_doubt("late".to_string())
        });
        assert_eq!(read.login, Login::in_doubt());
        assert!(read.notes[0].contains("not read within"));
    }
}

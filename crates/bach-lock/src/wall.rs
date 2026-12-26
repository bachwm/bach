use std::ffi::OsString;
use std::fs::{self, DirBuilder, File};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use bach_config::MAX_BYTES;
use bach_config::look::{self, Look, Named};
use rustix::fs::{FlockOperation, Mode, OFlags, flock, open};

use crate::files;
use crate::look::{Backdrop, Tones};

const SETTINGS: &str = "bach/lock.kdl";
const FOLDER: &str = "bach-lock";
const SAVED: &str = "background";
const NEW: &str = "background.new";
const LARGEST_PICTURE: usize = 256 << 20;
const LARGEST_SAVED: usize = 4 << 20;
const TROUBLES: usize = 8;

pub struct Places {
    home: PathBuf,
    settings: PathBuf,
    cache: PathBuf,
}

impl Places {
    pub fn named(var: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let whole = |name| {
            var(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        let home = whole("HOME")?;
        let beside = |name, inside: &str| whole(name).unwrap_or_else(|| home.join(inside));
        Some(Self {
            settings: beside("XDG_CONFIG_HOME", ".config").join(SETTINGS),
            cache: beside("XDG_CACHE_HOME", ".cache").join(FOLDER),
            home,
        })
    }

    pub fn saved(&self) -> Option<Backdrop> {
        let bytes = files::whole(&self.cache.join(SAVED), LARGEST_SAVED).ok()?;
        Backdrop::from_saved(&bytes)
    }

    pub fn prepares(&self, tones: Tones) -> (Option<Backdrop>, Vec<String>) {
        let (look, mut troubles) = self.look();
        let made = look.background.and_then(|named| {
            let path = match named {
                Named::FromTheRoot(path) => path,
                Named::FromHome(inside) => self.home.join(inside),
            };
            backdrop(&path).map_err(|why| troubles.push(why)).ok()
        });
        let made = made.map_or_else(|| Backdrop::plain(tones), |made| made.in_tones(tones));
        let unkept = self.keeps(&made.saved(), Write::write_all);
        let kept = unkept.is_empty().then_some(made);
        troubles.extend(unkept);
        (kept, troubles)
    }

    fn look(&self) -> (Look, Vec<String>) {
        let bytes = match files::whole(&self.settings, MAX_BYTES) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return (Look::default(), Vec::new());
            }
            Err(error) => return (Look::default(), vec![format!("lock.kdl: {error}")]),
        };
        match look::read(&bytes) {
            Ok(look) => (look, Vec::new()),
            Err(errors) => {
                let told = |error: &bach_config::Error| {
                    format!("lock.kdl, line {}: {}", error.line, error.message)
                };
                let troubles = errors.iter().take(TROUBLES - 1).map(told).collect();
                (Look::default(), troubles)
            }
        }
    }

    fn keeps(
        &self,
        wanted: &[u8],
        writes: impl FnOnce(&mut File, &[u8]) -> io::Result<()>,
    ) -> Vec<String> {
        let folder = self.folder();
        let kept = folder.as_ref().map_err(ToString::to_string);
        let kept = kept.and_then(|_| {
            let replaced = self.replaces(wanted, writes);
            replaced.map_err(|error| error.to_string())
        });
        let Err(error) = kept else {
            return Vec::new();
        };
        let mut troubles = vec![format!(
            "the background cannot be kept in {}: {error}",
            self.cache.display()
        )];
        for path in [NEW, SAVED].map(|name| self.cache.join(name)) {
            if let Err(error) = gone(&path) {
                troubles.push(format!("{} cannot be removed: {error}", path.display()));
            }
        }
        troubles
    }

    fn folder(&self) -> io::Result<File> {
        let mut makes = DirBuilder::new();
        makes.recursive(true).mode(0o700).create(&self.cache)?;
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let folder = File::from(open(&self.cache, flags, Mode::empty())?);
        flock(&folder, FlockOperation::LockExclusive)?;
        Ok(folder)
    }

    fn replaces(
        &self,
        wanted: &[u8],
        writes: impl FnOnce(&mut File, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        let new = self.cache.join(NEW);
        gone(&new)?;
        let mut opens = File::options();
        let mut file = opens.write(true).create_new(true).mode(0o600).open(&new)?;
        writes(&mut file, wanted)?;
        fs::rename(new, self.cache.join(SAVED))
    }
}

fn gone(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(())
        }
        done => done,
    }
}

fn backdrop(path: &Path) -> Result<Backdrop, String> {
    let named = path.display();
    let bytes = files::whole(path, LARGEST_PICTURE)
        .map_err(|error| format!("the background {named} cannot be read: {error}"))?;
    Backdrop::from_file(&bytes).map_err(|why| format!("the background {named}: {why}"))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    const PICTURE: &[u8] = include_bytes!("../tests/two-colours.jpg");

    struct Home(PathBuf);

    impl Home {
        fn new() -> Self {
            static NUMBER: AtomicU32 = AtomicU32::new(0);
            let number = NUMBER.fetch_add(1, Ordering::Relaxed);
            let name = format!("bach-lock-wall-{}-{number}", std::process::id());
            let home = std::env::temp_dir().join(name);
            fs::create_dir_all(home.join(".config/bach")).unwrap();
            Self(home)
        }

        fn places(&self) -> Places {
            Places::named(|name| (name == "HOME").then(|| self.0.clone().into())).unwrap()
        }

        fn settings(&self, text: &str) {
            fs::write(self.0.join(".config/bach/lock.kdl"), text).unwrap();
        }

        fn prepares(&self) -> String {
            self.places().prepares(Tones::BUILT_IN).1.join("\n")
        }

        fn kept(&self) -> PathBuf {
            self.0.join(".cache/bach-lock/background")
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn the_background_is_kept_for_the_lock_and_for_its_owner_alone() {
        let home = Home::new();
        fs::write(home.0.join("two.jpg"), PICTURE).unwrap();
        for path in [
            "~/two.jpg".to_string(),
            format!("{}/two.jpg", home.0.display()),
        ] {
            home.settings(&format!("version 1\nbackground \"{path}\"\n"));
            assert_eq!(home.prepares(), "");
            let made = Backdrop::from_file(PICTURE).unwrap().saved();
            assert_eq!(home.places().saved().unwrap().saved(), made);
            assert_eq!(
                (mode(&home.kept()), mode(home.kept().parent().unwrap())),
                (0o600, 0o700)
            );
            assert_eq!(
                fs::read_dir(home.kept().parent().unwrap()).unwrap().count(),
                1
            );
        }
    }

    #[test]
    fn a_background_that_is_not_wanted_or_cannot_be_read_any_more_gives_way_to_the_plain_one() {
        let home = Home::new();
        fs::write(home.0.join("two.jpg"), PICTURE).unwrap();
        fs::write(home.0.join("text.jpg"), "no picture").unwrap();
        let plain = Backdrop::plain(Tones::BUILT_IN).saved();
        let ends = [
            ("version 1\n", ""),
            (
                "version 1\nbackground \"~/gone.jpg\"\n",
                "gone.jpg cannot be read: No such file",
            ),
            (
                "version 1\nbackground \"~/text.jpg\"\n",
                "text.jpg: it is neither a JPEG nor a PNG",
            ),
            (
                "version 1\nbackground \"/dev/zero\"\n",
                "/dev/zero cannot be read: it is not a file",
            ),
            ("version 1\n\nblur 7\n", "lock.kdl, line 3: "),
        ];
        for (settings, says) in ends {
            home.settings("version 1\nbackground \"~/two.jpg\"\n");
            assert_eq!(home.prepares(), "");
            assert_ne!(fs::read(home.kept()).unwrap(), plain);
            home.settings(settings);
            let told = home.prepares();
            assert!(
                told.contains(says) && told.is_empty() == says.is_empty(),
                "{told}"
            );
            assert_eq!(fs::read(home.kept()).unwrap(), plain);
        }
    }

    #[test]
    fn without_settings_the_colours_are_kept_all_the_same() {
        let home = Home::new();
        let red = Tones {
            glow: [255, 0, 0],
            ..Tones::BUILT_IN
        };
        assert_eq!(home.places().prepares(red).1, [""; 0]);
        let kept = home.places().saved().unwrap();
        assert_eq!(kept.saved(), Backdrop::plain(red).saved());
    }

    #[test]
    fn a_kept_background_that_is_not_whole_is_passed_over() {
        let home = Home::new();
        fs::write(home.0.join("two.jpg"), PICTURE).unwrap();
        home.settings("version 1\nbackground \"~/two.jpg\"\n");
        assert_eq!(home.prepares(), "");
        let whole = fs::read(home.kept()).unwrap();
        for broken in [
            &whole[..whole.len() - 1],
            &whole[..30],
            b"",
            &[&whole[..], b"xx"].concat(),
        ] {
            fs::write(home.kept(), broken).unwrap();
            assert!(home.places().saved().is_none());
        }
        let mut other = whole.clone();
        other[20] = b'2';
        fs::write(home.kept(), &other).unwrap();
        assert!(home.places().saved().is_none());
        fs::remove_file(home.kept()).unwrap();
        rustix::fs::mkfifoat(rustix::fs::CWD, home.kept(), Mode::RUSR | Mode::WUSR).unwrap();
        assert!(home.places().saved().is_none());
    }

    #[test]
    fn a_folder_that_cannot_be_written_is_said_and_a_half_written_file_is_in_nobodys_way() {
        let home = Home::new();
        fs::write(home.0.join("two.jpg"), PICTURE).unwrap();
        home.settings("version 1\nbackground \"~/two.jpg\"\n");
        fs::write(home.0.join(".cache"), "a file").unwrap();
        assert!(home.prepares().contains("cannot be kept in"));
        fs::remove_file(home.0.join(".cache")).unwrap();
        assert_eq!(home.prepares(), "");
        fs::write(home.kept().with_extension("new"), "half").unwrap();
        assert_eq!(home.prepares(), "");
        assert!(!home.kept().with_extension("new").exists());
    }

    #[test]
    fn a_background_that_cannot_be_kept_takes_the_one_before_with_it() {
        let home = Home::new();
        fs::write(home.0.join("two.jpg"), PICTURE).unwrap();
        home.settings("version 1\nbackground \"~/two.jpg\"\n");
        let folder = home.kept().parent().unwrap().to_owned();
        let left = || {
            let left = fs::read_dir(&folder).unwrap();
            let left = left.map(|entry| entry.unwrap().file_name().into_string().unwrap());
            left.collect::<Vec<_>>()
        };
        assert_eq!(home.prepares(), "");
        assert!(home.places().saved().is_some());
        let told = home.places().keeps(b"half of it", |file, bytes| {
            file.write_all(&bytes[..4])?;
            assert_eq!(left().len(), 2);
            Err(ErrorKind::StorageFull.into())
        });
        assert!(told.len() == 1 && told[0].contains("cannot be kept in"));
        assert_eq!(left(), [""; 0]);

        assert_eq!(home.prepares(), "");
        fs::create_dir(folder.join(NEW)).unwrap();
        let (kept, told) = home.places().prepares(Tones::BUILT_IN);
        assert!(kept.is_none());
        let told = told.join("\n");
        assert!(told.contains("cannot be kept in"), "{told}");
        assert!(told.contains("background.new cannot be removed"), "{told}");
        assert_eq!(left(), [NEW]);
        fs::remove_dir(folder.join(NEW)).unwrap();
        assert!(home.places().prepares(Tones::BUILT_IN).0.is_some());
        assert!(home.places().saved().is_some());

        home.settings("version 1\n");
        fs::set_permissions(&folder, PermissionsExt::from_mode(0o500)).unwrap();
        let (kept, told) = home.places().prepares(Tones::BUILT_IN);
        fs::set_permissions(&folder, PermissionsExt::from_mode(0o700)).unwrap();
        let is_plain = fs::read(home.kept()).unwrap() == Backdrop::plain(Tones::BUILT_IN).saved();
        assert_eq!((kept.is_some(), told.is_empty()), (is_plain, is_plain));
    }

    #[test]
    fn the_folders_that_the_session_names_count_when_they_are_whole_paths() {
        let named = |config: &'static str| {
            Places::named(move |name| match name {
                "HOME" => Some("/home/kim".into()),
                "XDG_CONFIG_HOME" => Some(config.into()),
                "XDG_CACHE_HOME" => Some("/var/cache/kim".into()),
                _ => None,
            })
            .unwrap()
        };
        assert_eq!(
            named("/etc/kim").settings,
            Path::new("/etc/kim/bach/lock.kdl")
        );
        assert_eq!(
            named("etc").settings,
            Path::new("/home/kim/.config/bach/lock.kdl")
        );
        assert_eq!(named("").cache, Path::new("/var/cache/kim/bach-lock"));
        assert!(Places::named(|_| None).is_none());
        assert!(Places::named(|_| Some("home".into())).is_none());
    }
}

use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

const PATHS: usize = 32;
pub(super) const THEMES: usize = 16;
pub(super) const INDEX_CAP: u64 = 64 << 10;
const DEFAULT: &str = "default";

pub(super) struct Theme {
    dirs: Vec<PathBuf>,
}

impl Theme {
    pub(super) fn load(name: &str, paths: &[PathBuf]) -> Theme {
        let mut dirs = Vec::new();
        let mut seen = HashSet::new();
        let mut next = vec![name.to_owned()];
        while let Some(name) = next.pop() {
            if seen.len() >= THEMES {
                break;
            }
            if !named(&name) || !seen.insert(name.clone()) {
                continue;
            }
            let mut inherits = Vec::new();
            for path in paths.iter().take(PATHS) {
                let dir = path.join(&name);
                if !dir.is_dir() {
                    continue;
                }
                let inherited = inherits_of(&dir.join("index.theme"))
                    .or_else(|| (name != DEFAULT).then(|| String::from(DEFAULT)));
                dirs.push(dir);
                inherits.extend(inherited);
            }
            next.extend(inherits.into_iter().rev());
        }
        Theme { dirs }
    }

    pub(super) fn find(&self, icon: &str) -> Option<PathBuf> {
        if !named(icon) {
            return None;
        }
        self.dirs
            .iter()
            .map(|dir| dir.join("cursors").join(icon))
            .find(|path| path.is_file())
    }
}

fn named(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains('/')
}

fn inherits_of(index: &Path) -> Option<String> {
    if !std::fs::metadata(index).ok()?.is_file() {
        return None;
    }
    let mut content = Vec::new();
    File::open(index)
        .ok()?
        .take(INDEX_CAP + 1)
        .read_to_end(&mut content)
        .ok()?;
    if content.len() as u64 > INDEX_CAP {
        return None;
    }
    inherited(&String::from_utf8_lossy(&content))
}

fn inherited(content: &str) -> Option<String> {
    let apart = |ch: &char| ch.is_whitespace() || *ch == ';' || *ch == ',';
    content.lines().find_map(|line| {
        let rest = line
            .strip_prefix("Inherits")?
            .trim_start()
            .strip_prefix('=')?;
        let name: String = rest
            .chars()
            .skip_while(apart)
            .take_while(|ch| !apart(ch))
            .collect();
        (!name.is_empty()).then_some(name)
    })
}

pub(super) fn paths(
    home: Option<String>,
    xcursor_path: Option<String>,
    data_home: Option<String>,
    data_dirs: Option<String>,
) -> Vec<PathBuf> {
    let home = home.filter(|home| !home.is_empty()).map(PathBuf::from);
    let expand = |entry: &str| -> Option<PathBuf> {
        if entry.is_empty() {
            return None;
        }
        match entry.strip_prefix("~") {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                Some(home.as_ref()?.join(rest.trim_start_matches('/')))
            }
            _ => Some(PathBuf::from(entry)),
        }
    };
    let set = |value: Option<String>| value.filter(|value| !value.is_empty());
    if let Some(given) = set(xcursor_path) {
        return given.split(':').filter_map(expand).take(PATHS).collect();
    }
    let mut paths = Vec::new();
    match set(data_home) {
        Some(data_home) => paths.extend(expand(&data_home).map(|path| path.join("icons"))),
        None => paths.extend(home.as_ref().map(|home| home.join(".local/share/icons"))),
    }
    paths.extend(home.as_ref().map(|home| home.join(".icons")));
    match set(data_dirs) {
        Some(data_dirs) => {
            let room = PATHS.saturating_sub(paths.len());
            paths.extend(
                data_dirs
                    .split(':')
                    .filter_map(expand)
                    .take(room)
                    .map(|path| path.join("icons")),
            )
        }
        None => paths.extend([
            PathBuf::from("/usr/local/share/icons"),
            PathBuf::from("/usr/share/icons"),
        ]),
    }
    paths.push(PathBuf::from("/usr/share/pixmaps"));
    paths.extend(home.as_ref().map(|home| home.join(".cursors")));
    paths.push(PathBuf::from("/usr/share/cursors/xorg-x11"));
    paths.truncate(PATHS);
    paths
}

pub(super) fn from_environment() -> Vec<PathBuf> {
    let get = |name: &str| std::env::var(name).ok();
    paths(
        get("HOME"),
        get("XCURSOR_PATH"),
        get("XDG_DATA_HOME"),
        get("XDG_DATA_DIRS"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(what: &str) -> Folder {
            let path =
                std::env::temp_dir().join(format!("bach-theme-{what}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Folder(path)
        }

        fn theme(&self, name: &str, inherits: Option<&str>, icons: &[&str]) {
            let dir = self.0.join(name).join("cursors");
            std::fs::create_dir_all(&dir).unwrap();
            for icon in icons {
                std::fs::write(dir.join(icon), b"cursor").unwrap();
            }
            if let Some(inherits) = inherits {
                std::fs::write(
                    self.0.join(name).join("index.theme"),
                    format!("[Icon Theme]\nInherits={inherits}\n"),
                )
                .unwrap();
            }
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn an_icon_is_found_in_the_theme_then_what_it_inherits_then_the_default() {
        let folder = Folder::new("inherits");
        let other = Folder::new("inherits-other");
        folder.theme("mine", Some("parent"), &["text"]);
        other.theme("mine", None, &["wait"]);
        folder.theme("parent", None, &["hand", "text"]);
        folder.theme(DEFAULT, None, &["left_ptr", "hand"]);
        let paths = [folder.0.clone(), other.0.clone()];
        let theme = Theme::load("mine", &paths);
        let found = |icon: &str| theme.find(icon);
        assert_eq!(found("text"), Some(folder.0.join("mine/cursors/text")));
        assert_eq!(found("wait"), Some(other.0.join("mine/cursors/wait")));
        assert_eq!(found("hand"), Some(folder.0.join("parent/cursors/hand")));
        assert_eq!(
            found("left_ptr"),
            Some(folder.0.join("default/cursors/left_ptr"))
        );
        assert_eq!(found("crosshair"), None);
        assert_eq!(found("../parent/cursors/hand"), None);
        assert!(Theme::load("../mine", &paths).dirs.is_empty());
        assert!(Theme::load("absent", &paths).dirs.is_empty());
    }

    #[test]
    fn a_chain_of_themes_is_followed_only_so_far_and_a_loop_ends() {
        let folder = Folder::new("chain");
        let name = |at: usize| format!("t{at}");
        for at in 0..=THEMES {
            let icons: &[&str] = if at == THEMES - 1 {
                &["near"]
            } else if at == THEMES {
                &["far"]
            } else {
                &[]
            };
            folder.theme(&name(at), Some(&name(at + 1)), icons);
        }
        let paths = [folder.0.clone()];
        let theme = Theme::load("t0", &paths);
        assert_eq!(theme.dirs.len(), THEMES);
        assert!(theme.find("near").is_some());
        assert!(theme.find("far").is_none());
        folder.theme("a", Some("b"), &[]);
        folder.theme("b", Some("a"), &["here"]);
        let looped = Theme::load("a", &paths);
        assert_eq!(looped.dirs.len(), 2);
        assert!(looped.find("here").is_some());
    }

    #[test]
    fn an_index_too_long_or_not_a_file_is_not_read_and_the_default_is_inherited() {
        let folder = Folder::new("index");
        folder.theme("other", None, &["hand"]);
        folder.theme(DEFAULT, None, &["left_ptr"]);
        folder.theme("long", None, &[]);
        let mut long = b"Inherits=other\n".to_vec();
        long.resize(usize::try_from(INDEX_CAP).unwrap() + 1, b'#');
        std::fs::write(folder.0.join("long/index.theme"), &long).unwrap();
        folder.theme("fits", None, &[]);
        long.truncate(usize::try_from(INDEX_CAP).unwrap());
        std::fs::write(folder.0.join("fits/index.theme"), &long).unwrap();
        folder.theme("socket", None, &[]);
        let _listener =
            std::os::unix::net::UnixListener::bind(folder.0.join("socket/index.theme")).unwrap();
        let paths = [folder.0.clone()];
        let long = Theme::load("long", &paths);
        assert!(long.find("hand").is_none());
        assert!(long.find("left_ptr").is_some());
        assert!(Theme::load("fits", &paths).find("hand").is_some());
        let socket = Theme::load("socket", &paths);
        assert!(socket.find("left_ptr").is_some());
    }

    #[test]
    fn the_inherits_line_is_read_as_x_cursor_reads_it() {
        assert_eq!(
            inherited("[Icon Theme]\nInherits = ; Adwaita, other\n"),
            Some(String::from("Adwaita"))
        );
        assert_eq!(inherited("Inherits\nInherits=x"), Some(String::from("x")));
        assert_eq!(inherited("Name=x\n"), None);
        assert_eq!(inherited("Inherits=\n"), None);
    }

    #[test]
    fn the_places_themes_are_looked_for_follow_the_x_cursor_rules() {
        let some = |value: &str| Some(String::from(value));
        assert_eq!(
            paths(some("/h"), some("~/a::/b:~x"), None, None),
            [
                PathBuf::from("/h/a"),
                PathBuf::from("/b"),
                PathBuf::from("~x")
            ]
        );
        assert_eq!(
            paths(some("/h"), None, None, None),
            [
                "/h/.local/share/icons",
                "/h/.icons",
                "/usr/local/share/icons",
                "/usr/share/icons",
                "/usr/share/pixmaps",
                "/h/.cursors",
                "/usr/share/cursors/xorg-x11"
            ]
            .map(PathBuf::from)
        );
        assert_eq!(
            paths(None, None, some("/d"), some("/x:/y")),
            [
                "/d/icons",
                "/x/icons",
                "/y/icons",
                "/usr/share/pixmaps",
                "/usr/share/cursors/xorg-x11"
            ]
            .map(PathBuf::from)
        );
        let many = vec!["/p"; 100].join(":");
        assert_eq!(paths(None, Some(many.clone()), None, None).len(), PATHS);
        assert_eq!(paths(some("/h"), None, None, Some(many)).len(), PATHS);
    }
}

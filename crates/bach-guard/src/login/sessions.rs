use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{Mode, OFlags, open};

use crate::answer::shown;
use crate::service::OTHERS_MAY_WRITE;

pub const MOST: usize = 64;
const FOLDERS: &str = match option_env!("BACH_SESSION_FOLDERS") {
    Some(folders) => folders,
    None => "/usr/local/share/wayland-sessions:/usr/share/wayland-sessions",
};
const ENDING: &str = ".desktop";
const GROUP: &str = "[Desktop Entry]";
const LONGEST_ID: usize = 100;
const LARGEST: u64 = 64 * 1024;
const MOST_FILES: usize = 1_024;
const MOST_DESKTOPS: usize = 16;
const USUAL: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub command: Vec<String>,
    desktops: Vec<String>,
    needs: Vec<String>,
}

impl Session {
    pub fn told(&self) -> Vec<String> {
        let desktops = if self.desktops.is_empty() {
            self.id.clone()
        } else {
            self.desktops.join(":")
        };
        vec![
            "XDG_SESSION_TYPE=wayland".to_string(),
            format!("XDG_SESSION_DESKTOP={}", self.id),
            format!("XDG_CURRENT_DESKTOP={desktops}"),
        ]
    }
}

pub fn folders() -> Vec<PathBuf> {
    FOLDERS.split(':').map(PathBuf::from).collect()
}

pub fn programs() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = std::env::split_paths(&path)
        .filter(|folder| folder.is_absolute())
        .collect();
    folders.extend(USUAL.split(':').map(PathBuf::from));
    folders
}

pub fn listed(
    folders: &[PathBuf],
    programs: &[PathBuf],
    owner: u32,
) -> Result<Vec<Session>, String> {
    let mut sessions = found(folders, owner)?;
    sessions.retain(|session| session.needs.iter().all(|need| can_run(need, programs)));
    if sessions.is_empty() {
        return Err("no session is installed that can start".to_string());
    }
    sessions.truncate(MOST);
    Ok(sessions)
}

fn found(folders: &[PathBuf], owner: u32) -> Result<Vec<Session>, String> {
    let mut found: BTreeMap<String, Option<Session>> = BTreeMap::new();
    let mut why = None;
    for folder in folders {
        match ids_in(folder, owner) {
            Ok(ids) => {
                for id in ids {
                    found.entry(id).or_insert_with_key(|id| {
                        read(&folder.join(format!("{id}{ENDING}")), id, owner)
                    });
                }
            }
            Err(error) => {
                why.get_or_insert(error);
            }
        }
    }
    let mut sessions: Vec<Session> = found.into_values().flatten().collect();
    if sessions.is_empty() {
        return Err(why.unwrap_or_else(|| "no session is installed".to_string()));
    }
    sessions.sort_by_cached_key(|session| (session.title.to_lowercase(), session.id.clone()));
    Ok(sessions)
}

pub fn named(folders: &[PathBuf], owner: u32, id: &str) -> Result<Session, String> {
    let sessions = found(folders, owner)?;
    let mut sessions = sessions.into_iter();
    sessions
        .find(|session| session.id == id)
        .ok_or_else(|| "this session is not on the list any more".to_string())
}

pub fn is_an_id(id: &str) -> bool {
    let letter = |byte: u8| byte.is_ascii_alphanumeric() || b"._-".contains(&byte);
    (1..=LONGEST_ID).contains(&id.len()) && id.bytes().all(letter) && !id.starts_with(['-', '.'])
}

fn ids_in(folder: &Path, owner: u32) -> Result<Vec<String>, String> {
    let unread = |error| format!("cannot read {}: {error}", folder.display());
    let about = fs::metadata(folder).map_err(unread)?;
    if about.uid() != owner || about.mode() & OTHERS_MAY_WRITE != 0 {
        return Err(format!(
            "{} can be changed by others than root",
            folder.display()
        ));
    }
    let entries = fs::read_dir(folder).map_err(unread)?;
    let names = entries
        .take(MOST_FILES)
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok());
    Ok(names
        .filter_map(|name| Some(name.strip_suffix(ENDING)?.to_string()))
        .filter(|id| is_an_id(id))
        .collect())
}

fn read(path: &Path, id: &str, owner: u32) -> Option<Session> {
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY;
    let file = File::from(open(path, flags, Mode::empty()).ok()?);
    let about = file.metadata().ok()?;
    if !about.is_file() || about.uid() != owner || about.mode() & OTHERS_MAY_WRITE != 0 {
        return None;
    }
    let mut text = String::new();
    file.take(LARGEST + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > LARGEST {
        return None;
    }
    from_text(&text, id)
}

pub fn from_text(text: &str, id: &str) -> Option<Session> {
    let lines = text.lines().map(str::trim);
    let lines = lines.skip_while(|line| *line != GROUP).skip(1);
    let mut values: BTreeMap<&str, &str> = BTreeMap::new();
    for line in lines.take_while(|line| !line.starts_with('[')) {
        if let Some((key, value)) = line.split_once('=') {
            values.entry(key.trim_end()).or_insert(value.trim_start());
        }
    }
    let says_yes = |key| values.get(key).is_some_and(|value| *value == "true");
    if says_yes("Hidden") || says_yes("NoDisplay") {
        return None;
    }
    let command = words(&unescaped(values.get("Exec")?)?)?;
    let mut needs = vec![command.first()?.clone()];
    if let Some(program) = values.get("TryExec").filter(|program| !program.is_empty()) {
        needs.push(unescaped(program)?);
    }
    let title = values.get("Name").and_then(|name| unescaped(name));
    let title = shown(&title.unwrap_or_default());
    let desktops = values.get("DesktopNames").copied().unwrap_or_default();
    let desktops = desktops.split(';').map(str::trim);
    Some(Session {
        id: id.to_string(),
        title: if title.is_empty() {
            id.to_string()
        } else {
            title
        },
        command,
        desktops: desktops
            .filter(|name| is_an_id(name))
            .take(MOST_DESKTOPS)
            .map(str::to_string)
            .collect(),
        needs,
    })
}

fn can_run(program: &str, folders: &[PathBuf]) -> bool {
    let runs = |path: &Path| {
        fs::metadata(path)
            .is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
    };
    if program.starts_with('/') {
        return runs(Path::new(program));
    }
    !program.is_empty()
        && !program.contains('/')
        && folders.iter().any(|folder| runs(&folder.join(program)))
}

fn unescaped(value: &str) -> Option<String> {
    let mut plain = String::new();
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            plain.push(letter);
            continue;
        }
        match letters.next()? {
            's' => plain.push(' '),
            'n' => plain.push('\n'),
            't' => plain.push('\t'),
            'r' => plain.push('\r'),
            '\\' => plain.push('\\'),
            other => plain.extend(['\\', other]),
        }
    }
    Some(plain)
}

fn words(line: &str) -> Option<Vec<String>> {
    let mut words: Vec<String> = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut letters = line.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\0' => return None,
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '\\' if quoted => word.get_or_insert_default().push(letters.next()?),
            '%' => match letters.next()? {
                '%' => word.get_or_insert_default().push('%'),
                code if code.is_ascii_alphabetic() => {}
                _ => return None,
            },
            ' ' | '\t' | '\n' if !quoted => words.extend(word.take()),
            letter => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    (!quoted && words.first().is_some_and(|first| !first.is_empty())).then_some(words)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use rustix::process::geteuid;

    use super::*;
    use crate::tests::Folder;

    fn us() -> u32 {
        geteuid().as_raw()
    }

    fn may(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("other rights");
    }

    fn folder(files: &[(&str, &str)]) -> Folder {
        let folder = Folder::new();
        may(folder.path(), 0o755);
        for (name, text) in files {
            let path = folder.path().join(name);
            fs::write(&path, text).expect("a file");
            may(&path, 0o644);
        }
        folder
    }

    fn entry(name: &str, exec: &str) -> String {
        format!("[Desktop Entry]\nName={name}\nExec={exec}\n")
    }

    fn list(folders: &[PathBuf], owner: u32) -> Result<Vec<Session>, String> {
        let programs = Folder::new();
        for name in [
            "mine", "theirs", "sway", "plasma", "odd", "good", "open", "one",
        ] {
            let path = programs.path().join(name);
            fs::write(&path, "").expect("a program");
            may(&path, 0o755);
        }
        listed(folders, &[programs.path().to_path_buf()], owner)
    }

    fn ids(folders: &[&Folder]) -> Vec<String> {
        let folders: Vec<PathBuf> = folders.iter().map(|one| one.path().to_path_buf()).collect();
        let sessions = list(&folders, us()).unwrap_or_default();
        sessions.into_iter().map(|session| session.id).collect()
    }

    #[test]
    fn a_session_is_read_with_its_words_and_what_it_is_told() {
        let text = "# a note\n[Other]\nExec=no\n[Desktop Entry]\nName = Plasma (Wayland)\nName[de]=Anders\nExec=env A=1 \"/opt/a b\" --x=\"1 \\\\\\\\ 2\" 100%% %U\nDesktopNames=KDE;plasma;\n[Desktop Action x]\nExec=other\n";
        let session = from_text(text, "plasma").expect("a session");
        assert_eq!(session.title, "Plasma (Wayland)");
        assert_eq!(
            session.command,
            ["env", "A=1", "/opt/a b", "--x=1 \\ 2", "100%"]
        );
        assert_eq!(
            session.told(),
            [
                "XDG_SESSION_TYPE=wayland",
                "XDG_SESSION_DESKTOP=plasma",
                "XDG_CURRENT_DESKTOP=KDE:plasma"
            ]
        );
        let bare = from_text("[Desktop Entry]\nExec=bach --tty", "bach").expect("a session");
        assert_eq!(bare.title, "bach");
        assert_eq!(bare.told()[2], "XDG_CURRENT_DESKTOP=bach");
    }

    #[test]
    fn what_cannot_be_started_is_no_session() {
        for text in [
            "",
            "Exec=bach",
            "[Desktop Entry]\nName=Bach",
            "[Desktop Entry]\nExec=",
            "[Desktop Entry]\nExec=\"\"",
            "[Desktop Entry]\nExec=\"bach",
            "[Desktop Entry]\nExec=bach %",
            "[Desktop Entry]\nExec=bach\nHidden=true",
            "[Desktop Entry]\nExec=bach\nNoDisplay=true",
        ] {
            assert_eq!(from_text(text, "bach"), None, "{text}");
        }
    }

    #[test]
    fn a_session_whose_program_cannot_run_is_not_listed() {
        let programs = folder(&[("notes", "")]);
        let here = |name: &str| programs.path().join(name);
        fs::create_dir(here("folder")).expect("a folder");
        for name in ["env", "bach"] {
            fs::write(here(name), "").expect("a program");
            may(&here(name), 0o755);
        }
        let there = here("bach").display().to_string();
        let notes = here("notes").display().to_string();
        for (exec, tries, is_listed) in [
            ("bach --tty", "", true),
            ("env bach", "TryExec=bach", true),
            ("env sway", "TryExec=sway", false),
            (&there, "", true),
            ("bach", &format!("TryExec={there}"), true),
            ("bach", "TryExec=/not/there/bach", false),
            ("/not/there/bach", "", false),
            ("sway", "", false),
            ("notes", "", false),
            (&notes, "", false),
            ("folder", "", false),
            ("./bach", "", false),
            ("bach", "TryExec=", true),
        ] {
            let exec = exec.replace(there.as_str(), &format!("\"{there}\""));
            let entry = format!("{}{tries}\n", entry("x", &exec));
            let sessions = folder(&[("x.desktop", &entry)]);
            let folders = [sessions.path().to_path_buf()];
            let listed = listed(&folders, &[programs.path().to_path_buf()], us());
            assert_eq!(listed.is_ok(), is_listed, "{entry}: {listed:?}");
            assert!(named(&folders, us(), "x").is_ok());
        }
        let programs = super::programs();
        assert!(can_run("sh", &programs));
        assert!(programs.iter().all(|folder| folder.is_absolute()));
    }

    #[test]
    fn what_a_session_tells_greetd_has_an_end() {
        let names = "desktop;".repeat(2_000);
        let text = format!("[Desktop Entry]\nExec=bach\nDesktopNames={names}");
        let session = from_text(&text, "bach").expect("a session");
        assert_eq!(session.desktops.len(), MOST_DESKTOPS);
    }

    #[test]
    fn the_first_folder_wins_and_can_hide_one_of_the_second() {
        let first = folder(&[
            ("bach.desktop", &entry("Mine", "mine")),
            ("sway.desktop", "[Desktop Entry]\nExec=sway\nHidden=true"),
        ]);
        let second = folder(&[
            ("bach.desktop", &entry("Theirs", "theirs")),
            ("sway.desktop", &entry("Sway", "sway")),
            ("plasma.desktop", &entry("a plasma", "plasma")),
            ("notes.txt", "nothing"),
            ("a b.desktop", &entry("Odd", "odd")),
            ("-x.desktop", &entry("Odd", "odd")),
        ]);
        assert_eq!(ids(&[&first, &second]), ["plasma", "bach"]);
        let folders = [first.path().to_path_buf(), second.path().to_path_buf()];
        let bach = named(&folders, us(), "bach").expect("on the list");
        assert_eq!(bach.command, ["mine"]);
        assert!(named(&folders, us(), "sway").is_err());
    }

    #[test]
    fn only_what_nobody_else_can_change_counts() {
        let sessions = folder(&[
            ("good.desktop", &entry("Good", "good")),
            ("open.desktop", &entry("Open", "open")),
        ]);
        may(&sessions.path().join("open.desktop"), 0o666);
        symlink("good.desktop", sessions.path().join("link.desktop")).expect("a link");
        fs::create_dir(sessions.path().join("folder.desktop")).expect("a folder");
        assert_eq!(ids(&[&sessions]), ["good", "link"]);
        let folders = [sessions.path().to_path_buf()];
        assert!(list(&folders, us() + 1).is_err());
        may(sessions.path(), 0o775);
        let why = list(&folders, us()).expect_err("a folder that others can change");
        assert!(why.ends_with("can be changed by others than root"), "{why}");
        may(sessions.path(), 0o755);
    }

    #[test]
    fn a_list_that_cannot_be_read_says_why_and_a_long_one_is_cut() {
        let gone = [PathBuf::from("/not/there")];
        assert!(list(&gone, us()).is_err_and(|why| why.contains("/not/there")));
        let empty = folder(&[]);
        let none = list(&[empty.path().to_path_buf()], us());
        assert_eq!(none, Err("no session is installed".to_string()));
        let many = folder(&[]);
        for number in 0..MOST + 9 {
            let path = many.path().join(format!("s{number:03}.desktop"));
            fs::write(&path, entry(&format!("{number:03}"), "one")).expect("a file");
            may(&path, 0o644);
        }
        assert_eq!(ids(&[&many]).len(), MOST);
    }
}

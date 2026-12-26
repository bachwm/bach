use super::*;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

pub(crate) const SHIPPED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../share/bach/icons");
const SQUARE: &str =
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><path d="M0 0h2v4H0z"/></svg>"#;

pub(crate) struct Place(PathBuf);

impl Place {
    pub(crate) fn new() -> Place {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("bach-icons-{}-{number}", std::process::id());
        let place = env::temp_dir().join(name);
        fs::create_dir(&place).unwrap();
        Place(place)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shipped() -> Arc<Folder> {
    static FOLDER: OnceLock<Arc<Folder>> = OnceLock::new();
    let folder = FOLDER.get_or_init(|| Arc::new(Folder::at(Path::new(SHIPPED)).unwrap()));
    Arc::clone(folder)
}

pub(crate) fn icons() -> Icons {
    with(Folder::default())
}

fn with(own: Folder) -> Icons {
    Icons::of(Folders {
        own: Arc::new(own),
        shipped: shipped(),
    })
}

fn folder(files: &[(&str, &str)]) -> (Place, Folder) {
    let place = Place::new();
    for (name, written) in files {
        fs::write(place.path().join(name), written).unwrap();
    }
    let folder = Folder::at(place.path()).unwrap();
    (place, folder)
}

fn name_of(sign: Option<Sign>) -> Option<String> {
    sign.map(|sign| match sign {
        Sign::Icon(icon) => icon.name,
        Sign::Kind(kind) => format!("kind {}", kind.name()),
        Sign::Letters(letters) => letters,
    })
}

#[test]
fn every_shipped_file_can_be_drawn_and_has_names() {
    let icons = icons();
    let folder = shipped();
    assert!(folder.files.len() > 300);
    for name in folder.files.keys() {
        assert_eq!(name_of(icons.sign(name)).as_ref(), Some(name));
        assert!(folder.names.icons.contains(name), "{name} has no entry");
        assert!(Kind::named(name).is_none(), "{name} is a drawn icon too");
    }
    for name in &folder.names.icons {
        assert!(
            folder.files.contains_key(name) || Kind::named(name).is_some(),
            "{name} has no file"
        );
    }
}

#[test]
fn no_name_is_written_for_two_shipped_icons() {
    let written = fs::read_to_string(format!("{SHIPPED}/{NAMES}")).unwrap();
    let written: Value = serde_json::from_str(&written).unwrap();
    let mut seen = Vec::new();
    for (icon, called) in written.as_object().unwrap() {
        let any = |key: &str| called.get(key).is_some();
        let named = ["programs", "apps", "sites", "starts"].into_iter().any(any);
        assert!(named, "nothing leads to {icon}");
        for (key, names) in called.as_object().unwrap() {
            for name in names.as_array().into_iter().flatten() {
                let name = name.as_str().unwrap();
                assert_eq!(name, name.trim().to_lowercase());
                assert!(!seen.contains(&(key, name)), "{icon}: {name}");
                seen.push((key, name));
            }
            assert!(["programs", "apps", "sites", "starts", "from"].contains(&key.as_str()));
        }
    }
}

#[test]
fn a_file_stands_for_what_it_is_called() {
    let (_place, own) = folder(&[
        ("My-Tool.svg", SQUARE),
        ("hacker news.svg", SQUARE),
        ("notes.txt", SQUARE),
        (".svg", SQUARE),
    ]);
    let icons = with(own);
    let mine = Some("mytool".to_string());
    assert_eq!(name_of(icons.program("my-tool")), mine);
    assert_eq!(name_of(icons.program("mytool2.1")), mine);
    assert_eq!(name_of(icons.app("org.example.mytool")), mine);
    assert_eq!(name_of(icons.site("my tool")), mine);
    assert_eq!(name_of(icons.start("my tool: a page")), mine);
    assert_eq!(name_of(icons.start("my tools")), None);
    assert_eq!(name_of(icons.program("notes")), None);
    let site = icons.site("hacker news");
    assert_eq!(site, icons.sign("hackernews"));
    assert_ne!(site, self::icons().sign("hackernews"));
}

#[test]
fn the_own_folder_comes_before_the_shipped_one() {
    let names = r#"{"mine": {"programs": ["Vim", "wobble"], "sites": ["github"], "starts": ["my"]},
        "vim": {"programs": ["wobbler"], "apps": 3}, "monitor": {"programs": ["ruby"]},
        "nowhere": {"programs": ["nano"]}, "other": []}"#;
    let (_place, own) = folder(&[("mine.svg", SQUARE), ("ruby.svg", SQUARE), (NAMES, names)]);
    let icons = with(own);
    let program = |name: &str| name_of(icons.program(name)).unwrap();
    assert_eq!(program("vim"), "mine");
    assert_eq!(program("wobble"), "mine");
    assert_eq!(program("wobbler"), "vim");
    assert_eq!(program("vimdiff"), "vim");
    assert_eq!(program("nano"), "nano");
    assert_eq!(program("ruby"), "kind monitor");
    assert_eq!(icons.program("mine"), None);
    assert_eq!(name_of(icons.site("github")).unwrap(), "mine");
    assert_eq!(name_of(icons.start("my: page")).unwrap(), "mine");
    assert_eq!(icons.start("mything"), None);
}

#[test]
fn an_own_name_for_a_word_of_an_app_comes_before_a_shipped_one_for_all_of_it() {
    let (_place, own) = folder(&[
        ("chrome.svg", SQUARE),
        ("python.svg", SQUARE),
        ("fire.svg", SQUARE),
        (NAMES, r#"{"fire": {"apps": ["mozilla"]}}"#),
    ]);
    let icons = with(own);
    let shipped = self::icons();
    let app = |icons: &Icons, name: &str| name_of(icons.app(name)).unwrap();
    assert_eq!(app(&icons, "com.google.chrome"), "chrome");
    assert_eq!(app(&shipped, "com.google.chrome"), "googlechrome");
    assert_eq!(app(&icons, "org.mozilla.firefox"), "fire");
    assert_eq!(icons.program("python3.12"), icons.sign("python"));
    assert_ne!(icons.program("python3.12"), shipped.sign("python"));
}

#[test]
fn a_file_can_take_the_place_of_a_drawn_icon_and_a_bad_one_takes_none() {
    let (_place, own) = folder(&[
        ("terminal.svg", SQUARE),
        ("vim.svg", "<svg"),
        ("mail.svg", ""),
    ]);
    let icons = with(own);
    assert_eq!(name_of(icons.sign("terminal")).unwrap(), "terminal");
    assert_eq!(icons.sign("vim"), self::icons().sign("vim"));
    assert_eq!(name_of(icons.sign("mail")).unwrap(), "kind mail");
    assert_eq!(icons.sign("wobble"), None);
}

#[test]
fn a_folder_is_another_one_once_a_file_in_it_changed() {
    let (place, own) = folder(&[("a.svg", SQUARE)]);
    let again = || Folder::at(place.path()).unwrap();
    assert_eq!(again(), own);
    fs::write(place.path().join("a.svg"), format!("{SQUARE} ")).unwrap();
    let changed = again();
    assert_ne!(changed, own);
    fs::write(place.path().join("a.png"), "").unwrap();
    assert_eq!(again(), changed);
    fs::write(place.path().join(NAMES), r#"{"a": {"apps": ["b"]}}"#).unwrap();
    assert_ne!(again(), changed);
    assert_eq!(Folder::at(&place.path().join("nowhere")), None);
}

#[test]
fn a_file_that_is_too_large_is_no_icon() {
    let long = format!("{SQUARE}{}", " ".repeat(LARGEST as usize));
    let (_place, own) = folder(&[("vim.svg", &long), (NAMES, &long)]);
    assert_eq!(own.names, Names::default());
    assert_eq!(with(own).sign("vim"), icons().sign("vim"));
}

#[test]
fn a_file_that_grew_too_large_after_the_folder_was_looked_at_is_no_icon() {
    let (place, own) = folder(&[("vim.svg", SQUARE)]);
    let long = format!("{SQUARE}{}", " ".repeat(LARGEST as usize));
    fs::write(place.path().join("vim.svg"), long).unwrap();
    assert_eq!(with(own.clone()).sign("vim"), icons().sign("vim"));
    fs::write(place.path().join("vim.svg"), SQUARE).unwrap();
    assert_ne!(with(own).sign("vim"), icons().sign("vim"));
}

#[test]
fn a_pipe_that_nobody_writes_to_holds_nothing_up() {
    let (place, _) = folder(&[("vim.svg", SQUARE)]);
    let pipe = place.path().join(NAMES);
    let made = std::process::Command::new("mkfifo").arg(pipe).status();
    assert!(made.unwrap().success());
    let own = Folder::at(place.path()).unwrap();
    assert_eq!(own.names, Names::default());
    assert_ne!(with(own).sign("vim"), icons().sign("vim"));
}

#[test]
fn a_rule_can_write_the_name_of_a_file_as_the_file_is_called() {
    let (_place, own) = folder(&[("My-Tool.svg", SQUARE), ("ab.svg", SQUARE)]);
    let icons = with(own);
    let shown = |sign: &str| {
        let signs = crate::sign::Signs::read(&format!(r#"{{"x": "{sign}"}}"#));
        let tenant = crate::sign::tests::tenant("x", "", &[]);
        name_of(Some(signs.of(tenant.app(), &icons))).unwrap()
    };
    assert_eq!(shown("My-Tool"), "mytool");
    assert_eq!(shown("my-tool"), "mytool");
    assert_eq!(shown("Terminal"), "kind terminal");
    assert_eq!(shown("ab"), "ab");
    assert_eq!(shown("AB"), "AB");
    assert_eq!(shown("Wobble"), "Wobb");
}

#[test]
fn the_folders_are_where_the_session_says() {
    let of = |told: &[(&str, &str)]| {
        Places::told(|name| {
            let mut told = told.iter();
            told.find(|(one, _)| *one == name)
                .map(|(_, path)| PathBuf::from(path))
        })
    };
    let usual = of(&[("HOME", "/h")]);
    assert_eq!(usual.own, Some(PathBuf::from("/h/.config/bach/icons")));
    let shipped = |places: &Places| {
        let shipped = places.shipped.iter().map(|path| path.display().to_string());
        shipped.collect::<Vec<String>>().join(" ")
    };
    assert_eq!(
        shipped(&usual),
        "/h/.local/share/bach/icons /usr/local/share/bach/icons /usr/share/bach/icons"
    );
    let told = of(&[
        ("HOME", "/h"),
        ("XDG_CONFIG_HOME", "/c"),
        ("XDG_DATA_HOME", "relative"),
        ("XDG_DATA_DIRS", "/a:b:/d"),
    ]);
    assert_eq!(told.own, Some(PathBuf::from("/c/bach/icons")));
    assert_eq!(
        shipped(&told),
        "/h/.local/share/bach/icons /a/bach/icons /d/bach/icons"
    );
    assert_eq!(of(&[]).own, None);
}

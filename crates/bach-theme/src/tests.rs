use std::cell::RefCell;
use std::fs::File;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

const AURORA_FILE: &str = include_str!("../../../share/bach/themes/aurora.kdl");

static FOLDERS: AtomicU32 = AtomicU32::new(0);

struct Home(PathBuf);

impl Home {
    fn new() -> Home {
        let number = FOLDERS.fetch_add(1, Ordering::Relaxed);
        let name = format!("bach-theme-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Home(folder)
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn followed(&self) -> Followed {
        Followed::at(
            Some(self.0.join("own")),
            self.0.join("shared"),
            Some(self.0.join("by-hand")),
        )
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn hears(followed: &mut Followed) -> (bool, Vec<String>) {
    let said = RefCell::new(Vec::new());
    let changed = followed.looks(|line| said.borrow_mut().push(line.to_string()));
    (changed, said.take())
}

fn sand() -> String {
    AURORA_FILE.replacen("background \"#0b0f16\"", "background \"#14100b\"", 1)
}

#[test]
fn the_files_lie_beside_the_other_settings() {
    let named = |config: Option<&'static str>, home: Option<&'static str>| {
        Followed::named(move |name| match name {
            "XDG_CONFIG_HOME" => config.map(OsString::from),
            "HOME" => home.map(OsString::from),
            _ => None,
        })
        .own
    };
    let at = |path: &str| Some(PathBuf::from(path));
    assert_eq!(named(Some("/c"), Some("/h")), at("/c/bach"));
    assert_eq!(named(Some("c"), Some("/h")), at("/h/.config/bach"));
    assert_eq!(named(None, None), None);
}

#[test]
fn without_any_file_it_is_aurora_in_dark() {
    let home = Home::new();
    let mut followed = home.followed();
    assert_eq!(hears(&mut followed), (false, vec![]));
    assert_eq!(followed.colours_of(Part::Apps), BUILT_IN.dark);
    let mut homeless = Followed::at(None, home.0.join("shared"), None);
    assert_eq!(hears(&mut homeless), (false, vec![]));
}

#[test]
fn a_saved_choice_counts_at_the_next_look() {
    let home = Home::new();
    let mut followed = home.followed();
    hears(&mut followed);
    home.put("own/theme.kdl", "version 1\nmode light\n");
    assert_eq!(hears(&mut followed), (true, vec![]));
    assert_eq!(followed.colours_of(Part::Apps), BUILT_IN.light);
    assert_eq!(hears(&mut followed), (false, vec![]));
    std::fs::remove_file(home.0.join("own/theme.kdl")).unwrap();
    assert_eq!(hears(&mut followed), (true, vec![]));
    assert_eq!(followed.colours_of(Part::Apps), BUILT_IN.dark);
}

#[test]
fn a_theme_is_looked_for_in_the_persons_own_folder_first() {
    let home = Home::new();
    home.put("own/theme.kdl", "version 1\ntheme \"sand\"\n");
    home.put("shared/themes/sand.kdl", AURORA_FILE);
    let mut followed = home.followed();
    assert_eq!(hears(&mut followed), (false, vec![]));
    home.put("own/themes/sand.kdl", &sand());
    assert_eq!(hears(&mut followed), (true, vec![]));
    assert_eq!(
        followed.colours_of(Part::Apps).background,
        [0x14, 0x10, 0x0b]
    );
    std::fs::remove_file(home.0.join("own/themes/sand.kdl")).unwrap();
    assert_eq!(hears(&mut followed), (true, vec![]));
    assert_eq!(followed.colours_of(Part::Apps), BUILT_IN.dark);
}

#[test]
fn aurora_needs_no_file_but_can_be_replaced_by_the_persons_own() {
    let home = Home::new();
    home.put("shared/themes/aurora.kdl", "broken");
    let mut followed = home.followed();
    assert_eq!(hears(&mut followed), (false, vec![]));
    home.put("own/themes/aurora.kdl", &sand());
    assert_eq!(hears(&mut followed), (true, vec![]));
}

#[test]
fn a_mistake_keeps_the_colours_from_before_and_is_told_once() {
    let home = Home::new();
    home.put("own/theme.kdl", "version 1\nmode light\n");
    let mut followed = home.followed();
    hears(&mut followed);
    for (file, text) in [
        ("own/theme.kdl", "version 1\nmode grey\n"),
        ("own/theme.kdl", "version 1\ntheme \"sand\"\n"),
        ("own/themes/sand.kdl", "version 1\n"),
    ] {
        home.put(file, text);
        let (changed, said) = hears(&mut followed);
        assert!(!changed, "{text}");
        assert_eq!(
            said.last().unwrap(),
            "going on with the colours from before"
        );
        assert_eq!(hears(&mut followed), (false, vec![]));
        assert_eq!(followed.colours_of(Part::Apps), BUILT_IN.light);
    }
    home.put("own/themes/sand.kdl", &sand());
    assert_eq!(hears(&mut followed), (true, vec![]));
    assert_eq!(
        followed.colours_of(Part::Apps).background,
        [0x14, 0x10, 0x0b]
    );
    home.put("own/theme.kdl", "version 1\nmode grey\n");
    assert_eq!(hears(&mut followed).1.len(), 2);
    home.put("own/themes/sand.kdl", "version 1\n");
    assert_eq!(hears(&mut followed), (false, vec![]));
}

#[test]
fn a_mistake_that_ends_a_choice_by_hand_keeps_the_colours_too() {
    let home = Home::new();
    home.put("own/theme.kdl", "version 1\n");
    home.put("by-hand", "light");
    let mut followed = home.followed();
    hears(&mut followed);
    let saves = |text: &str| {
        home.put("own/theme.kdl", text);
        let file = File::options()
            .write(true)
            .open(home.0.join("own/theme.kdl"));
        let later = std::time::SystemTime::now() + Duration::from_secs(2);
        file.unwrap().set_modified(later).unwrap();
    };
    saves("version 1\nmode grey\n");
    let (changed, said) = hears(&mut followed);
    assert_eq!((changed, said.len()), (false, 2));
    assert_eq!(hears(&mut followed), (false, vec![]));
    assert_eq!(followed.colours_of(Part::Apps), BUILT_IN.light);
    saves("version 1\nmode dark\n");
    assert_eq!(hears(&mut followed), (true, vec![]));
    assert_eq!(followed.colours_of(Part::Apps), BUILT_IN.dark);
}

#[test]
fn another_mode_is_a_change_also_in_a_theme_that_looks_the_same_in_both() {
    let home = Home::new();
    let sand = sand();
    let (dark, _) = sand.split_once("\nlight {").unwrap();
    let block = dark.split_once("\ndark {").unwrap().1;
    home.put("own/themes/sand.kdl", &format!("{dark}\nlight {{{block}"));
    home.put("own/theme.kdl", "version 1\ntheme \"sand\"\n");
    let mut followed = home.followed();
    assert_eq!(hears(&mut followed), (true, vec![]));
    home.put("by-hand", "light");
    assert_eq!(hears(&mut followed), (true, vec![]));
}

#[test]
fn a_missing_theme_at_the_start_is_aurora_in_the_mode_that_was_chosen() {
    let home = Home::new();
    home.put("own/theme.kdl", "version 1\ntheme \"sand\"\nmode light\n");
    let mut followed = home.followed();
    let (changed, said) = hears(&mut followed);
    assert!(changed);
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(said[1], "starting with the theme `aurora` instead");
    assert_eq!(followed.colours_of(Part::Apps), BUILT_IN.light);
}

#[test]
fn a_mode_chosen_by_hand_counts_until_the_file_is_saved_again() {
    let home = Home::new();
    home.put("own/theme.kdl", "version 1\n");
    let mut followed = home.followed();
    hears(&mut followed);
    home.put("by-hand", "light\n");
    assert_eq!(hears(&mut followed), (true, vec![]));
    assert_eq!(followed.colours_of(Part::Apps), BUILT_IN.light);
    assert_eq!(followed.dark(), BUILT_IN.dark);
    home.put("own/theme.kdl", "version 1\nmode dark\n");
    let later = std::time::SystemTime::now() + Duration::from_secs(2);
    let file = File::options()
        .write(true)
        .open(home.0.join("own/theme.kdl"));
    file.unwrap().set_modified(later).unwrap();
    assert_eq!(hears(&mut followed), (true, vec![]));
    assert_eq!(followed.mode(), Shade::Dark);
    for text in ["", "grey"] {
        home.put("by-hand", text);
        assert_eq!(hears(&mut followed), (false, vec![]));
    }
}

#[test]
fn a_part_that_is_always_dark_stays_so_in_the_same_theme() {
    let home = Home::new();
    let text = "version 1\nmode light\nalways-dark \"terminal\" \"bar\"\n";
    home.put("own/theme.kdl", "version 1\nmode light\n");
    let mut followed = home.followed();
    hears(&mut followed);
    home.put("own/theme.kdl", text);
    assert_eq!(hears(&mut followed), (true, vec![]));
    for (part, colours) in [
        (Part::Terminal, BUILT_IN.dark),
        (Part::Bar, BUILT_IN.dark),
        (Part::Windows, BUILT_IN.light),
    ] {
        assert_eq!(followed.colours_of(part), colours);
    }
    home.put("by-hand", "dark");
    hears(&mut followed);
    home.put("by-hand", "light");
    hears(&mut followed);
    assert_eq!(followed.mode_of(Part::Terminal), Shade::Dark);
}

#[test]
fn a_picked_theme_is_saved_and_ends_the_choice_by_hand() {
    let home = Home::new();
    home.put("shared/themes/gilt.kdl", &sand());
    let mut followed = home.followed();
    hears(&mut followed);
    assert_eq!(followed.name(), "aurora");
    home.put("by-hand", "light");
    hears(&mut followed);
    assert_eq!(followed.mode(), Shade::Light);
    std::thread::sleep(Duration::from_millis(20));
    followed.picks("gilt", Shade::Dark).unwrap();
    assert_eq!(hears(&mut followed), (true, vec![]));
    assert_eq!((followed.name(), followed.mode()), ("gilt", Shade::Dark));
    assert_eq!(followed.dark().background, [0x14, 0x10, 0x0b]);
    let saved = std::fs::read_to_string(home.0.join("own/theme.kdl")).unwrap();
    assert_eq!(saved, "version 1\ntheme \"gilt\"\nmode dark\n");
    let left = std::fs::read_dir(home.0.join("own")).unwrap().count();
    assert_eq!(left, 1);
}

#[test]
fn picking_keeps_a_link_and_leaves_a_file_with_a_mistake_alone() {
    let home = Home::new();
    home.put("dots/theme.kdl", "version 1\naccent \"#ff8800\"\n");
    std::fs::create_dir_all(home.0.join("own")).unwrap();
    let link = home.0.join("own/theme.kdl");
    std::os::unix::fs::symlink("../dots/theme.kdl", &link).unwrap();
    let mut followed = home.followed();
    hears(&mut followed);
    followed.picks("aurora", Shade::Light).unwrap();
    assert!(link.is_symlink());
    let read = || std::fs::read_to_string(home.0.join("dots/theme.kdl")).unwrap();
    assert_eq!(
        read(),
        "version 1\naccent \"#ff8800\"\ntheme \"aurora\"\nmode light\n"
    );
    let wrong = "version 1\nmode grey\n";
    home.put("dots/theme.kdl", wrong);
    let why = followed.picks("aurora", Shade::Dark).unwrap_err();
    assert!(why.contains("theme.kdl:2"), "{why}");
    assert_eq!(read(), wrong);
    std::fs::remove_file(home.0.join("dots/theme.kdl")).unwrap();
    assert!(followed.picks("aurora", Shade::Dark).is_err());
    assert!(link.is_symlink());
    let homeless = Followed::at(None, home.0.join("shared"), None);
    assert!(homeless.picks("aurora", Shade::Dark).is_err());
}

#[test]
fn saving_never_writes_over_a_file_that_lies_beside_it() {
    let home = Home::new();
    let beside = format!("own/theme.kdl.{}", std::process::id());
    home.put(&beside, "a copy");
    assert!(home.followed().picks("aurora", Shade::Dark).is_err());
    let kept = std::fs::read_to_string(home.0.join(&beside)).unwrap();
    assert_eq!(kept, "a copy");
    assert!(!home.0.join("own/theme.kdl").exists());
}

#[test]
fn the_themes_on_offer_are_those_that_can_be_read() {
    let home = Home::new();
    home.put("shared/themes/gilt.kdl", &sand());
    home.put("shared/themes/reef.kdl", "version 1");
    home.put("own/theme.kdl", "version 1\naccent \"#ff8800\"\n");
    let mut followed = home.followed();
    hears(&mut followed);
    let offers = followed.offers();
    let names: Vec<_> = offers.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, ["aurora", "gilt"]);
    assert_eq!(offers[0].1.dark, followed.dark());
    assert_eq!(offers[0].1.light.accent, [0xff, 0x88, 0x00]);
}

#[test]
fn every_theme_that_bach_brings_is_on_offer() {
    let share = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../share/bach");
    let followed = Followed::at(None, share.clone(), None);
    assert_eq!(followed.offers().len(), BROUGHT.len());
    let files = std::fs::read_dir(share.join(THEMES)).unwrap().count();
    assert_eq!(files, BROUGHT.len());
}

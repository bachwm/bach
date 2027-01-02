use std::path::Path;

use super::*;

const WM: &str = include_str!("../../../../share/bach/templates/wm.kdl");
const KEYS: &str = include_str!("../../../../share/bach/desktop/keys");
const INSTALLED: &str = "/usr/share/bach/desktop/";
const OF_BACH: &str = "Ctrl + Alt + Shift + l";

const TERMINAL: &str = "\"kitty\" \"--config\" \"/usr/share/bach/desktop/kitty.conf\"";
const LAUNCHER: &str = "\"/usr/share/bach/desktop/themed\" \"fuzzel\" \"--config\" \"@fuzzel.ini\"";

fn shown() -> Vec<(&'static str, Vec<String>)> {
    let one = |line: &str| vec![line.to_string()];
    let arrows = |with: &str, what: &str| {
        ["Left", "Down", "Up", "Right"]
            .map(|arrow| {
                let way = arrow.to_lowercase();
                format!("\"{with}{arrow}\" {what} {way}")
            })
            .to_vec()
    };
    let numbers = |with: &str, what: &str| {
        (1..=10)
            .map(|number| format!("\"{with}{}\" {what} {number}", number % 10))
            .collect()
    };
    vec![
        (
            "Super + Return",
            vec![format!("\"Mod+Return\" run {TERMINAL}")],
        ),
        ("Super + d", vec![format!("\"Mod+d\" run {LAUNCHER}")]),
        (
            "Super + F1",
            one("\"Mod+F1\" run \"/usr/share/bach/desktop/keys\""),
        ),
        (
            "Super + F2",
            one("\"Mod+F2\" run \"bach-theme\" \"toggle\""),
        ),
        ("Super + Shift + q", one("\"Mod+Shift+q\" close")),
        ("Super + arrows", arrows("Mod+", "focus")),
        ("Super + Shift + arrows", arrows("Mod+Shift+", "move")),
        ("Super + 1 to 0", numbers("Mod+", "workspace")),
        (
            "Super + Shift + 1 to 0",
            numbers("Mod+Shift+", "send-to-workspace"),
        ),
        ("Super + f", one("\"Mod+f\" fullscreen")),
        ("Super + Shift + Space", one("\"Mod+Shift+space\" float")),
        ("Super + r", one("\"Mod+r\" mode \"resize\"")),
        ("Super + o", one("\"Mod+o\" overview")),
        ("Alt + Tab", one("\"Alt+Tab\" switch-window next")),
        ("Super + Escape", one("\"Mod+Escape\" run \"bach-logout\"")),
        ("Print", one("\"Print\" run \"bach-screenshot\"")),
    ]
}

fn read(text: &str) -> Settings {
    from_bytes(text.as_bytes(), Vec::new()).unwrap()
}

fn has(settings: &Settings, line: &str) -> bool {
    let mode = "mode \"resize\" { bind \"Escape\" mode \"default\"; }";
    let one = read(&format!(
        "version 1\nno-default-keys\nkeys {{ bind {line}; }}\n{mode}\n"
    ));
    let (_, _, wanted) = one.bindings.keys().next().unwrap();
    let mut keys = settings.bindings.keys();
    keys.any(|(_, mode, key)| mode == "default" && key == wanted)
}

#[test]
fn the_desktop_starts_with_a_file_that_bach_wm_takes() {
    let desktop = read(WM);
    let keys = desktop.bindings.keys().count();
    let usual = Settings::i3(Vec::new());
    assert!(keys > usual.bindings.keys().count(), "{keys}");
}

#[test]
fn the_desktop_switches_on_only_what_it_needs() {
    let mut on: Vec<&str> = WM
        .lines()
        .filter(|line| line.starts_with(|first: char| first.is_ascii_alphabetic()))
        .map(|line| line.split(' ').next().unwrap())
        .collect();
    on.dedup();
    let needed = ["version", "terminal", "focus", "gaps", "corners", "shadow"];
    assert_eq!(on, [&needed[..], &["autostart", "keys"]].concat());
}

#[test]
fn every_file_that_the_desktop_names_is_installed_with_it() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../share/bach/desktop");
    let mut named = 0;
    let beside = std::fs::read_dir(&folder).unwrap();
    let texts = beside.filter_map(|entry| std::fs::read_to_string(entry.unwrap().path()).ok());
    for text in texts.chain([WM.to_string()]) {
        for rest in text.split(INSTALLED).skip(1) {
            let ends = |c: char| !c.is_ascii_alphanumeric() && !"._-".contains(c);
            let name = rest.split(ends).next().unwrap();
            assert!(folder.join(name).is_file(), "{name}");
            named += 1;
        }
    }
    assert!(named > 8, "{named}");
}

#[test]
fn the_list_of_keys_shows_what_the_keys_of_the_desktop_do() {
    let list = KEYS.split("<<'END'\n").nth(1).unwrap();
    let mut listed: Vec<&str> = list
        .lines()
        .take_while(|line| *line != "END")
        .map(|line| line.split("  ").next().unwrap())
        .collect();
    let mut told: Vec<&str> = shown().iter().map(|(keys, _)| *keys).collect();
    told.push(OF_BACH);
    listed.sort_unstable();
    told.sort_unstable();
    assert_eq!(listed, told);
    let desktop = read(WM);
    for line in shown().iter().flat_map(|(_, lines)| lines) {
        assert!(has(&desktop, line), "{line}");
    }
}

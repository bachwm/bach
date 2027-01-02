use bach_config::wm::{Action, Looks};
use bach_wm_model::keys::KEY_RETURN;

use super::*;

const TEMPLATE: &str = include_str!("../../../../share/bach/templates/wm.kdl");

fn terminal() -> Vec<String> {
    vec!["kitty".to_string()]
}

fn read(text: &str) -> Settings {
    from_bytes(text.as_bytes(), terminal()).unwrap()
}

fn alike(settings: Settings) -> Settings {
    let mut settings = settings;
    settings.wears(dress(bach_theme::BUILT_IN.dark));
    settings.looks = Looks::default();
    settings
}

fn on(wanted: impl Fn(usize, &str) -> bool) -> Settings {
    let lines = TEMPLATE.lines().enumerate().map(|(at, line)| {
        let node = line.strip_prefix("/-").filter(|node| wanted(at, node));
        format!("{}\n", node.unwrap_or(line))
    });
    read(&lines.collect::<String>())
}

fn off_and_no_example() -> Vec<(usize, &'static str)> {
    let mut found = Vec::new();
    let (mut example, mut in_text) = (false, false);
    for (at, line) in TEMPLATE.lines().enumerate() {
        let text = line.starts_with("//");
        if text {
            example = (example && in_text) || line.contains("Example");
        } else if line.starts_with("/-") && !example {
            found.push((at, line));
        }
        in_text = text;
    }
    found
}

#[test]
fn what_the_template_does_not_call_an_example_is_what_bach_wm_does_by_itself() {
    let shown = off_and_no_example();
    assert!(shown.len() > 14, "{shown:?}");
    for (line, text) in shown {
        assert!(
            alike(on(|at, _| at == line)) == alike(read(TEMPLATE)),
            "line {} changes something: {text}",
            line + 1
        );
    }
}

#[test]
fn without_what_the_desktop_sets_the_template_is_what_bach_wm_does_by_itself() {
    let (before, rest) = TEMPLATE.split_once("    // From here on,").unwrap();
    let (_, after) = rest.split_once("\n}\n").unwrap();
    let set = [
        "terminal ",
        "focus ",
        "gaps ",
        "corners ",
        "shadow ",
        "autostart ",
    ];
    let kept = before
        .lines()
        .filter(|line| !set.iter().any(|name| line.starts_with(name)));
    let kept: String = kept.map(|line| format!("{line}\n")).collect();
    assert_eq!(
        read(&format!("{kept}}}\n{after}")),
        Settings::i3(terminal())
    );
    let said = "version 1\nfocus follows-mouse\ngaps inner=5 outer=10\ncorners radius=8\n";
    assert_eq!(alike(read(said)), alike(Settings::i3(terminal())));
}

#[test]
fn everything_in_the_template_can_be_on_at_once() {
    let all = TEMPLATE.replace("/-no-default-keys", "").replace("/-", "");
    assert_ne!(read(&all), read(TEMPLATE));
}

#[test]
fn the_template_lists_every_key_that_bach_wm_has_by_itself() {
    let listed = on(|_, node| {
        ["no-default-keys", "mode"]
            .iter()
            .any(|name| node.starts_with(name))
    });
    let keys = |settings: &Settings| -> Vec<_> {
        settings
            .bindings
            .keys()
            .map(|(_, mode, key)| (mode.to_string(), key.clone()))
            .collect()
    };
    let listed = keys(&listed);
    let missing: Vec<_> = keys(&Settings::i3(terminal()))
        .into_iter()
        .filter(|key| !listed.contains(key))
        .collect();
    assert_eq!(missing.len(), 1, "{missing:?}");
    let (_, only) = missing.first().unwrap();
    assert_eq!(only.keysym, KEY_RETURN);
    assert_eq!(only.action, Action::Run(terminal()).into());
}

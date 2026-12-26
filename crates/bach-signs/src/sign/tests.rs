use super::*;
use crate::icons::tests::{SHIPPED, icons};

pub(crate) struct Tenant {
    app: String,
    title: String,
    runs: Vec<Names>,
}

pub(crate) fn tenant(app: &str, title: &str, runs: &[&[&str]]) -> Tenant {
    let names = |names: &&[&str]| names.iter().map(ToString::to_string).collect();
    Tenant {
        app: app.to_string(),
        title: title.to_string(),
        runs: runs.iter().map(names).collect(),
    }
}

impl Tenant {
    pub(crate) fn app(&self) -> App<'_> {
        App {
            app: &self.app,
            title: &self.title,
            runs: &self.runs,
        }
    }
}

fn sign_of(app: &str, title: &str) -> Sign {
    Signs::default().of(tenant(app, title, &[]).app(), &icons())
}

fn logo(name: &str) -> Sign {
    icons().sign(name).unwrap()
}

fn kind(app: &str) -> Sign {
    sign_of(app, "")
}

#[test]
fn an_app_is_known_by_a_word_of_its_name() {
    for (app, wanted) in [
        ("kitty", Kind::Terminal),
        ("org.kde.falkon", Kind::Browser),
        ("Code", Kind::Editor),
        ("code-oss", Kind::Editor),
        ("org.gnome.Fractal", Kind::Chat),
        ("org.gnome.Nautilus", Kind::Files),
        ("org.pwmt.zathura", Kind::Document),
    ] {
        assert_eq!(kind(app), Sign::Kind(wanted), "{app}");
    }
}

#[test]
fn an_app_of_no_kind_gets_its_first_letter() {
    let letter = |app: &str, wanted: &str| {
        assert_eq!(kind(app), Sign::Letters(wanted.to_string()), "{app}");
    };
    letter("com.example.Wobble", "W");
    letter("stern", "S");
    letter("éclair", "É");
    letter("some.app.", "S");
    letter("", "?");
    letter("--", "?");
}

#[test]
fn the_settings_of_the_bar_come_first_and_the_closest_pattern_counts() {
    let signs = Signs::read(
        r#"{"*": "document", "kitty": "λ", "org.*.Fire*": "chat", "org.*": "mail",
            "long": " abcdef ", "empty": "", "number": 3}"#,
    );
    let own = |app: &str| signs.of(tenant(app, "", &[]).app(), &icons());
    let letters = |text: &str| Sign::Letters(text.to_string());
    assert_eq!(own("kitty"), letters("λ"));
    assert_eq!(own("Kitty"), letters("λ"));
    assert_eq!(own("org.mozilla.firefox"), Sign::Kind(Kind::Chat));
    assert_eq!(own("org.gimp"), Sign::Kind(Kind::Mail));
    assert_eq!(own("long"), letters("abcd"));
    assert_eq!(own("empty"), Sign::Kind(Kind::Document));
    assert_eq!(own("number"), Sign::Kind(Kind::Document));
    for nothing in ["", "nonsense", "[1]", "\"web\""] {
        assert_eq!(Signs::read(nothing), Signs::default());
    }
}

#[test]
fn a_star_stands_for_any_text() {
    for (pattern, app, wanted) in [
        ("a*", "abc", true),
        ("*c", "abc", true),
        ("a*c", "abc", true),
        ("a*c", "ab", false),
        ("ab*bc", "abc", false),
        ("*b*", "abc", true),
        ("*bb*b", "abbb", true),
        ("*bb*b", "abb", false),
        ("abc", "abcd", false),
        ("", "", true),
        ("*", "", true),
    ] {
        assert_eq!(fits(pattern, app), wanted, "{pattern} {app}");
    }
}

#[test]
fn every_kind_has_a_name_of_its_own_and_a_shape_inside_its_square() {
    for (index, kind) in Kind::ALL.iter().enumerate() {
        assert_eq!(
            Kind::ALL.iter().position(|one| one.name() == kind.name()),
            Some(index)
        );
        assert!(!kind.shapes().is_empty());
        for shape in kind.shapes() {
            let points = match *shape {
                Line(points) | Loop(points) => points.to_vec(),
                Oval((x, y), (wide, high)) => vec![(x - wide, y - high), (x + wide, y + high)],
                Frame((x, y), (wide, high), _) => vec![(x, y), (x + wide, y + high)],
            };
            let inside = |side: f32| (2.0..=22.0).contains(&side);
            assert!(points.iter().all(|(x, y)| inside(*x) && inside(*y)));
        }
    }
}

#[test]
fn no_app_is_of_two_kinds() {
    let mut apps: Vec<&str> = Kind::ALL
        .iter()
        .flat_map(|kind| kind.apps())
        .copied()
        .collect();
    let all = apps.len();
    apps.sort_unstable();
    apps.dedup();
    assert_eq!(apps.len(), all);
}

#[test]
fn an_app_with_a_logo_shows_it() {
    assert_eq!(kind("org.telegram.desktop"), logo("telegram"));
    assert_eq!(kind("vesktop"), logo("discord"));
    assert_eq!(kind("nvim"), logo("neovim"));
    assert_eq!(kind("neovide"), logo("neovim"));
    assert_eq!(kind("org.mozilla.firefox"), logo("firefox"));
    assert_eq!(kind("jetbrains-idea-ce"), logo("intellij"));
    assert_eq!(kind("libreoffice-writer"), logo("libreofficewriter"));
    assert_eq!(kind("chrome-claude.ai__-Default"), logo("claude"));
}

#[test]
fn without_the_shipped_icons_the_drawn_ones_are_left() {
    let none = Icons::default();
    let of = |app: &str, title: &str, runs: &[&[&str]]| {
        Signs::default().of(tenant(app, title, runs).app(), &none)
    };
    assert_eq!(of("Slack", "", &[]), Sign::Kind(Kind::Chat));
    assert_eq!(of("kitty", "~", &[&["nvim"]]), Sign::Kind(Kind::Editor));
    let title = "bachwm/bach: A compositor — Mozilla Firefox";
    assert_eq!(of("firefox", title, &[]), Sign::Kind(Kind::Browser));
}

#[test]
fn every_name_of_the_shipped_icons_leads_to_its_icon() {
    let names = std::fs::read_to_string(format!("{SHIPPED}/names.json")).unwrap();
    let names: Value = serde_json::from_str(&names).unwrap();
    let signs = Signs::default();
    let icons = icons();
    for (icon, called) in names.as_object().unwrap() {
        let wanted = icons.sign(icon).expect(icon);
        for (key, app) in [("programs", "kitty"), ("apps", ""), ("sites", "firefox")] {
            let called = called.get(key).and_then(Value::as_array);
            for name in called.into_iter().flatten().filter_map(Value::as_str) {
                let page = format!("A page - {name} — Mozilla Firefox");
                let tenant = match key {
                    "programs" => tenant(app, "~", &[&[name]]),
                    "apps" => tenant(name, "", &[]),
                    _ => tenant(app, &page, &[]),
                };
                assert_eq!(signs.of(tenant.app(), &icons), wanted, "{icon}: {name}");
            }
        }
    }
}

#[test]
fn a_terminal_shows_what_runs_in_front() {
    let of = |title: &str, runs: &[&[&str]]| {
        Signs::default().of(tenant("kitty", title, runs).app(), &icons())
    };
    let terminal = Sign::Kind(Kind::Terminal);
    let claude = logo("claude");
    assert_eq!(of("~/bach", &[&["zsh"]]), terminal);
    assert_eq!(of("vim notes", &[&["zsh"]]), terminal);
    assert_eq!(of("~", &[&["nvim"]]), logo("neovim"));
    assert_eq!(of("~", &[&["gemini", "node"]]), logo("gemini"));
    assert_eq!(of("~", &[&["server", "node"]]), logo("node"));
    let script = inside::names(b"claude\n", b"node\0/lib/claude-code/cli.js");
    let script: Vec<&str> = script.iter().map(String::as_str).collect();
    assert_eq!(of("~", &[&script]), claude);
    assert_eq!(of("~", &[&["btop"]]), Sign::Kind(Kind::Monitor));
    assert_eq!(of("~", &[&["neomutt"]]), Sign::Kind(Kind::Mail));
    assert_eq!(of("~", &[&["bpytop"]]), Sign::Kind(Kind::Monitor));
    assert_eq!(of("~", &[&["python3.12"]]), logo("python"));
    assert_eq!(of("~", &[&["wobble"]]), terminal);
    assert_eq!(of("✳ Fix the bar", &[&["claude"]]), claude);
    assert_eq!(of("vim notes", &[&["ssh"]]), logo("vim"));
    assert_eq!(of("host: ~", &[&["ssh"]]), terminal);
    assert_eq!(of("host: ~", &[&["tmux"]]), logo("tmux"));
}

#[test]
fn the_title_says_what_runs_when_the_programs_do_not() {
    let of = |title: &str, runs: &[&[&str]]| {
        Signs::default().of(tenant("foot", title, runs).app(), &icons())
    };
    let terminal = Sign::Kind(Kind::Terminal);
    assert_eq!(of("/usr/bin/nvim notes", &[]), logo("neovim"));
    assert_eq!(of("⠂ Fix the bar", &[]), logo("claude"));
    assert_eq!(of("~/bach", &[]), terminal);
    assert_eq!(of("", &[]), terminal);
    let tabs: &[&[&str]] = &[&["zsh"], &["claude"], &["python"]];
    assert_eq!(of("✳ Fix the bar", tabs), logo("claude"));
    assert_eq!(of("python3 server.py", tabs), logo("python"));
    assert_eq!(of("~/bach", tabs), terminal);
    assert_eq!(of("vim notes", tabs), terminal);
    assert_eq!(of("~", &[&["vim"], &["vim"]]), logo("vim"));
    let [gemini, server]: [&[&str]; 2] = [&["gemini", "node"], &["server", "node"]];
    for tabs in [[gemini, server], [server, gemini]] {
        assert_eq!(of("node server.js", &tabs), logo("node"));
        assert_eq!(of("gemini", &tabs), logo("gemini"));
    }
    assert_eq!(of("node gemini.js", &[gemini, &["zsh"]]), logo("gemini"));
}

#[test]
fn a_title_that_ends_with_its_program_says_which_window_is_in_front() {
    let of = |title: &str, runs: &[&[&str]]| {
        Signs::default().of(tenant("kitty", title, runs).app(), &icons())
    };
    let terminal = Sign::Kind(Kind::Terminal);
    let split: &[&[&str]] = &[&["nvim"], &["zsh"], &["vim"], &["emacs"]];
    assert_eq!(of("x.lua (/tmp) - Nvim", split), logo("neovim"));
    assert_eq!(of("x.lua + (~/a - b) - NVIM", split), logo("neovim"));
    assert_eq!(of("notes (~) - VIM1", split), logo("vim"));
    assert_eq!(of("vim notes - Nvim", split), logo("vim"));
    assert_eq!(of("notes - GNU Emacs at x1", split), logo("emacs"));
    assert_eq!(of("/tmp", split), terminal);
    assert_eq!(of("a talk on nvim", split), terminal);
    assert_eq!(of("x.lua (/tmp) - Nvim", &[&["zsh"], &["bash"]]), terminal);
    assert_eq!(of("x.lua (/tmp) - Nvim", &[&["zsh"]]), terminal);
    assert_eq!(of("x.lua (/tmp) - Nvim", &[&["ssh"]]), logo("neovim"));
    assert_eq!(of("x.lua (/tmp) - Nvim", &[]), logo("neovim"));
    assert_eq!(of("the way to go - node at home", &[]), terminal);
}

#[test]
fn a_word_of_the_title_that_names_several_windows_counts_itself() {
    let of = |title: &str, runs: &[&[&str]]| {
        Signs::default().of(tenant("kitty", title, runs).app(), &icons())
    };
    let terminal = Sign::Kind(Kind::Terminal);
    let nodes: &[&[&str]] = &[&["gemini", "node"], &["server", "node"]];
    assert_eq!(of("vim notes - node", nodes), logo("node"));
    assert_eq!(of("node - Nvim", nodes), logo("node"));
    let gemini: &[&[&str]] = &[&["gemini", "node"], &["zsh"]];
    assert_eq!(of("notes - gemini node", gemini), logo("gemini"));
    assert_eq!(of("notes - gemini node", nodes), terminal);
    let shells: &[&[&str]] = &[&["vim", "bash"], &["nano", "bash"]];
    assert_eq!(of("bash - Nvim", shells), terminal);
    assert_eq!(of("notes - vim and nano", shells), terminal);
    assert_eq!(of("notes - vim and vim", shells), logo("vim"));
}

#[test]
fn the_version_in_the_title_tells_two_tabs_apart() {
    let versions: &[&[&str]] = &[&["vim", "python3.11"], &["nano", "python3.12"]];
    let of = |title: &str| Signs::default().of(tenant("kitty", title, versions).app(), &icons());
    assert_eq!(of("python3.11 vim.py"), logo("vim"));
    assert_eq!(of("python3.12 nano.py"), logo("nano"));
    assert_eq!(of("python3 vim.py"), logo("python"));
}

#[test]
fn a_rule_for_a_program_comes_before_one_for_all_whatever_its_version() {
    let shown = |written: &str, name: &str| {
        let signs = Signs::read(written);
        signs.of(tenant("kitty", "~", &[&[name]]).app(), &icons())
    };
    let letters = |text: &str| Sign::Letters(text.to_string());
    let two = r#"{"program:python": "P", "program:*": "terminal"}"#;
    assert_eq!(shown(two, "python3.12"), letters("P"));
    assert_eq!(shown(two, "vim"), Sign::Kind(Kind::Terminal));
    let three = r#"{"program:python": "P", "program:python3.12": "N", "program:*": "all"}"#;
    assert_eq!(shown(three, "python3.12"), letters("N"));
    assert_eq!(shown(three, "python3.11"), letters("P"));
}

#[test]
fn a_browser_shows_the_site_of_the_page() {
    for (title, wanted) in [
        ("(3) Lofi beats - YouTube — Mozilla Firefox", "youtube"),
        ("YouTube - Google Chrome", "youtube"),
        ("(12) YouTube — Mozilla Firefox", "youtube"),
        ("youtube - Google Search — Mozilla Firefox", "google"),
        ("Google — Mozilla Firefox Private Browsing", "google"),
        ("Inbox (3) - me@example.com - Gmail - Chromium", "gmail"),
        ("Plan - Google Docs", "googledocs"),
        ("Google Calendar - Week of June 1", "googlecalendar"),
        (
            "Fix it by someone · Pull Request #3 · bachwm/bach",
            "github",
        ),
        ("bachwm/bach: A compositor — Mozilla Firefox", "github"),
        ("GitHub · Where software is built", "github"),
        (
            "Claude (language model) - Wikipedia — Mozilla Firefox",
            "wikipedia",
        ),
        ("New chat - Claude - Brave", "claude"),
        ("Home / X — Mozilla Firefox", "x"),
        ("Which bar? : r/unixporn — Mozilla Firefox", "reddit"),
        ("Discord | #general | Rust — Mozilla Firefox", "discord"),
        (
            "rust - What is a lifetime? - Stack Overflow",
            "stackoverflow",
        ),
    ] {
        assert_eq!(sign_of("firefox", title), logo(wanted), "{title}");
    }
    for title in [
        "Mozilla Firefox",
        "New Tab - Google Chrome",
        "",
        "Claude Monet and his garden — Mozilla Firefox",
        "Googled: a story - Some Paper",
        "Notes : a / b",
    ] {
        assert_eq!(sign_of("firefox", title), logo("firefox"), "{title}");
    }
    assert_eq!(sign_of("mpv", "YouTube"), logo("mpv"));
}

#[test]
fn own_icons_can_name_a_program_a_title_or_a_logo() {
    let signs = Signs::read(
        r#"{"program:lazy*": "github", "program: vim": "λ", "title:*neomutt*": "mail",
            "program:base64": "64", "kitty": "K", "wobble": "terminal", "firefox": "vim"}"#,
    );
    let of = |app: &str, title: &str, runs: &[&[&str]]| {
        signs.of(tenant(app, title, runs).app(), &icons())
    };
    let letters = |text: &str| Sign::Letters(text.to_string());
    assert_eq!(of("kitty", "~", &[&["lazygit"]]), logo("github"));
    assert_eq!(of("kitty", "~", &[&["vim"]]), letters("λ"));
    assert_eq!(of("kitty", "~", &[&["vim9.1"]]), letters("λ"));
    assert_eq!(of("kitty", "~", &[&["base64"]]), letters("64"));
    assert_eq!(of("kitty", "~", &[&["nvim"]]), logo("neovim"));
    assert_eq!(of("kitty", "~", &[&["zsh"]]), letters("K"));
    assert_eq!(
        of("kitty", "Neomutt: inbox", &[&["zsh"]]),
        Sign::Kind(Kind::Mail)
    );
    assert_eq!(of("wobble", "~", &[&["nvim"]]), logo("neovim"));
    assert_eq!(of("firefox", "A page", &[]), logo("vim"));
    assert_eq!(of("firefox", "YouTube", &[]), logo("youtube"));
    assert!(signs.is_a_terminal("wobble"));
    assert!(signs.is_a_terminal("kitty"));
    assert!(!signs.is_a_terminal("firefox"));
}

use crate::syntax::{Entry, Node, Value};
use crate::{
    Command, Error, Errors, Output, Settings, block, command, examine_partly, leaf, settings,
    version_first, yes_no,
};

pub const OWN_LOGIN: &str = "bach-login";
pub const LOGIN_CONTRACT: &str = "login 1";
const TAKES: [&str; 8] = [
    "keyboard",
    "lid-closed-panel",
    "main-screen",
    "mouse",
    "name",
    "output",
    "screens-off-after-minutes",
    "touchpad",
];
const SCREENS: [&str; 3] = ["main-screen", "name", "output"];
const LOGIN: &str = "login";
const VERSION: &str = "version";
const BLOCK: &str = "`login` takes a block and no value, as in `login { show-last-name no; }`";
const CONTRACT: &str = "`contract` takes `\"login 1\"`, in quotes: it is the only way in which Bach works with a login program, and it is meant when the line is left out";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    pub program: Option<Command>,
    pub shows_last_name: bool,
    pub settings: Settings,
}

impl Default for Login {
    fn default() -> Login {
        Login {
            program: None,
            shows_last_name: true,
            settings: Settings::default(),
        }
    }
}

impl Login {
    pub fn in_doubt() -> Login {
        Login {
            shows_last_name: false,
            ..Login::default()
        }
    }
}

pub fn read(bytes: &[u8]) -> (Login, Vec<Error>) {
    let (login, errors, _) = examine_partly(bytes, login);
    (login.unwrap_or_else(Login::in_doubt), errors)
}

pub fn left_by_a_person(bytes: &[u8]) -> Option<Settings> {
    let (Login { settings, .. }, errors) = read(bytes);
    let placed = |output: Output| Output {
        mirror: None,
        mode: None,
        screen: None,
        ..output
    };
    errors.is_empty().then(|| Settings {
        main_screen: settings.main_screen,
        outputs: settings.outputs.into_iter().map(placed).collect(),
        ..Settings::default()
    })
}

fn login(nodes: &[Node], errors: &mut Errors<'_>) -> Login {
    let is_known =
        |node: &&Node| [LOGIN, VERSION].contains(&node.name.as_str()) || is_taken(node, &TAKES);
    for node in nodes.iter().filter(|node| !is_known(node)) {
        let takes = TAKES.map(|name| format!("`{name}`")).join(", ");
        let name = &node.name;
        errors.add(
            node.at,
            format!("`login.kdl` knows no setting `{name}`; it holds `{LOGIN}`, {takes}"),
        );
    }
    let mut blocks = nodes.iter().filter(|node| node.name == LOGIN);
    let mut login = blocks.next().map_or_else(Login::default, |first| {
        let read = inside(first, errors);
        let again = blocks.map(|node| {
            errors.again(node.at, first.at, |earlier| {
                format!("`{LOGIN}` is set twice; the first time is on line {earlier}")
            });
        });
        match again.count() {
            0 => read,
            _ => Login::in_doubt(),
        }
    });
    let others = nodes
        .iter()
        .filter(|node| node.name == VERSION || is_taken(node, &TAKES))
        .cloned();
    let has_a_version = nodes.first().is_some_and(|node| node.name == VERSION);
    let others: Vec<Node> = if has_a_version {
        others.collect()
    } else {
        let _ = version_first(nodes, errors);
        std::iter::once(version()).chain(others).collect()
    };
    login.settings = settings(&others, errors);
    if errors.count > 0 && !screens_are_right(nodes) {
        login.settings.names.clear();
        login.settings.outputs.clear();
        login.settings.main_screen.clear();
    }
    login
}

fn is_taken(node: &Node, names: &[&str]) -> bool {
    names.contains(&node.name.as_str())
}

fn version() -> Node {
    Node {
        name: VERSION.to_string(),
        at: 0,
        entries: vec![Entry {
            key: None,
            value: Value::Number(crate::VERSION.to_string()),
            at: 0,
        }],
        opens: None,
        children: None,
    }
}

fn screens_are_right(nodes: &[Node]) -> bool {
    let screens = nodes
        .iter()
        .filter(|node| is_taken(node, &SCREENS))
        .cloned();
    let screens: Vec<Node> = std::iter::once(version()).chain(screens).collect();
    let mut errors = Errors {
        bytes: &[],
        found: Vec::new(),
        count: 0,
        looked: 0,
    };
    settings(&screens, &mut errors);
    errors.count == 0
}

fn inside(node: &Node, errors: &mut Errors<'_>) -> Login {
    let mut login = Login::default();
    let is_right = block(node, BLOCK, errors, |child, errors| {
        match child.name.as_str() {
            "program" => {
                let is_own = |named: &Command| named.program == OWN_LOGIN && named.args.is_empty();
                login.program = command(child, errors).filter(|named| !is_own(named));
            }
            "contract" => {
                leaf(child, CONTRACT, errors, |value| {
                    matches!(value, Value::Text(text) if text == LOGIN_CONTRACT).then_some(())
                });
            }
            "show-last-name" => {
                login.shows_last_name = yes_no(child, errors).unwrap_or_default();
            }
            _ => return false,
        }
        true
    });
    if is_right { login } else { Login::in_doubt() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Keyboard, LidClosedPanel, Mouse, Output, Switch, Touchpad};

    fn whole(text: &str) -> Login {
        let (login, errors) = read(format!("version 1\n{text}\n").as_bytes());
        assert_eq!(errors, []);
        login
    }

    fn partly(text: &str) -> (Login, Vec<String>) {
        let (login, errors) = read(format!("version 1\n{text}\n").as_bytes());
        assert!(!errors.is_empty());
        (login, errors.iter().map(ToString::to_string).collect())
    }

    #[test]
    fn a_file_with_nothing_but_its_version_keeps_what_is_built_in() {
        assert_eq!(whole(""), Login::default());
        assert_eq!(whole("login {\n}"), Login::default());
        assert!(Login::default().shows_last_name);
    }

    #[test]
    fn what_a_person_left_only_places_scales_and_turns_monitors() {
        let left = |text: &str| left_by_a_person(format!("version 1\n{text}\n").as_bytes());
        let harmless =
            "output \"big\" {\nscale 1.5\nturned right\nflipped yes\nposition x=0 y=0\n}";
        let kept = whole(&format!("main-screen \"big\"\n{harmless}")).settings;
        assert_eq!((kept.outputs.len(), kept.main_screen.len()), (1, 1));
        let more = "login {\nprogram \"theirs\"\n}\nkeyboard {\nlayout \"de\"\n}\nname \"small\" \"big\"\nscreens-off-after-minutes 1";
        assert_eq!(
            left(&format!("main-screen \"big\"\n{harmless}\n{more}")),
            Some(kept)
        );
        let dark = "output \"big\" {\nmode \"800x600\"\nscreen off\n}\noutput \"small\" {\nmirror \"big\"\n}";
        let dark = left(dark).unwrap();
        for output in &dark.outputs {
            let hides = (&output.mode, &output.screen, &output.mirror);
            assert_eq!(hides, (&None, &None, &None));
        }
        assert_eq!(dark.outputs.len(), 2);
        for wrong in [
            "output \"big\" {\nscale 99\n}",
            "profile \"desk\" {\n}",
            "{",
        ] {
            assert_eq!(left(&format!("{harmless}\n{wrong}")), None, "{wrong}");
        }
        assert_eq!(left_by_a_person(b"\0\xff"), None);
        assert_eq!(left_by_a_person(harmless.as_bytes()), None);
    }

    #[test]
    fn another_program_is_named_with_its_words_and_the_contract_may_be_left_out() {
        let command = Command {
            program: "my-login".to_string(),
            args: vec!["--dark".to_string()],
        };
        for contract in ["", "contract \"login 1\""] {
            let login = whole(&format!(
                "login {{\nprogram \"my-login\" \"--dark\"\n{contract}\n}}"
            ));
            assert_eq!(login.program, Some(command.clone()));
            assert!(login.shows_last_name);
        }
        assert_eq!(
            whole("login {\nprogram \"bach-login\"\n}"),
            Login::default()
        );
        let ours = whole("login {\nprogram \"bach-login\" \"--dark\"\n}");
        assert!(ours.program.is_some());
        assert!(!whole("login {\nshow-last-name no\n}").shows_last_name);
    }

    #[test]
    fn the_screens_and_what_a_person_types_and_points_with_are_set_as_in_config_kdl() {
        let file = "name \"big\" \"DEL-1\"\nmain-screen \"big\" \"DEL-2\"\noutput \"big\" {\nscale 1.5\nscreen on\n}\nkeyboard {\nlayout \"de\"\n}\ntouchpad {\ntap no\n}\nmouse {\nleft-handed yes\n}\nlid-closed-panel lit-when-alone\nscreens-off-after-minutes 5\n";
        let settings = whole(file).settings;
        assert_eq!(
            settings,
            crate::read(format!("version 1\n{file}").as_bytes()).unwrap()
        );
        assert_eq!(settings.main_screen, ["big", "DEL-2"]);
        let [output]: [Output; 1] = settings.outputs.try_into().unwrap();
        assert_eq!(
            (output.scale_120, output.screen),
            (Some(180), Some(Switch::On))
        );
        let keyboard = Keyboard {
            layout: Some("de".to_string()),
            ..Keyboard::default()
        };
        assert_eq!(settings.keyboard, Some(keyboard));
        let touchpad = Touchpad {
            tap: Some(false),
            ..Touchpad::default()
        };
        assert_eq!(settings.touchpad, Some(touchpad));
        let mouse = Mouse {
            left_handed: Some(true),
            ..Mouse::default()
        };
        assert_eq!(settings.mouse, Some(mouse));
        assert_eq!(
            settings.lid_closed_panel,
            Some(LidClosedPanel::LitWhenAlone)
        );
        assert_eq!(settings.screens_off_after_minutes, Some(5));
    }

    #[test]
    fn what_starts_a_program_or_belongs_to_a_session_is_no_setting_of_the_login() {
        for (name, line) in [
            ("window-manager", "window-manager \"bach-wm\""),
            ("emergency-terminal", "emergency-terminal \"kitty\""),
            ("lock", "lock {\n}"),
            ("x11-apps", "x11-apps sharp"),
            ("lid-closed-on-battery", "lid-closed-on-battery sleep"),
            ("power-button", "power-button sleep"),
            ("profile", "profile \"Desk\" {\n}"),
            ("grace-period-ms", "grace-period-ms 0"),
        ] {
            let (login, errors) = partly(line);
            assert_eq!(login, Login::default());
            assert_eq!(
                errors,
                [format!(
                    "2:1: `login.kdl` knows no setting `{name}`; it holds `login`, `keyboard`, `lid-closed-panel`, `main-screen`, `mouse`, `name`, `output`, `screens-off-after-minutes`, `touchpad`"
                )]
            );
        }
    }

    #[test]
    fn a_mistake_costs_only_the_part_it_stands_in() {
        const KEYS: &str = "keyboard {\nlayout \"de\"\n}\n";
        const SCREEN: &str = "main-screen \"DEL-1\"\noutput \"DEL-1\" {\nscale 1.5\n}\n";
        let right = whole(&format!("{KEYS}{SCREEN}"));
        let (login, _) = partly(&format!("{KEYS}{SCREEN}mouse {{\nspeed 300\n}}"));
        assert_eq!(login, right);
        let (login, _) = partly(&format!(
            "{KEYS}{SCREEN}output \"DEL-2\" {{\nmirror \"DEL-2\"\n}}"
        ));
        assert_eq!(login, whole(KEYS));
        for wrong in ["name \"big\" \"big\"", "main-screen \"DEL-2\""] {
            let (login, _) = partly(&format!("{KEYS}{SCREEN}{wrong}"));
            assert_eq!(login, whole(KEYS), "{wrong}");
        }
        let screen = "output \"DEL-1\" {\nscale 1.5\n}\n";
        let (login, _) = partly(&format!("{KEYS}{screen}main-screen 3"));
        assert_eq!(login, whole(KEYS));
        let (login, _) = partly(&format!(
            "{SCREEN}keyboard {{\nlayout \"de\"\nrepeat-rate 900\n}}"
        ));
        assert_eq!(login, whole(SCREEN));
        let (login, errors) = read(format!("version 2\n{KEYS}{SCREEN}").as_bytes());
        assert_eq!((login, errors.len()), (right.clone(), 1));
        let (login, errors) = read(format!("{KEYS}{SCREEN}").as_bytes());
        assert_eq!((login, errors.len()), (right, 1));
    }

    #[test]
    fn a_missing_version_takes_nothing_along() {
        let name = "name \"big\" \"DEL-1\"\n";
        let output = "output \"big\" {\nscale 1.5\n}\n";
        for file in [format!("{name}{output}"), format!("{output}{name}")] {
            let (login, errors) = read(file.as_bytes());
            assert_eq!(login, whole(&file));
            assert_eq!(
                (login.settings.names.len(), login.settings.outputs.len()),
                (1, 1)
            );
            let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
            assert_eq!(
                errors,
                ["1:1: the first setting in the file must be `version 1`"]
            );
        }
        let (login, errors) = read(format!("lock {{\n}}\n{name}{output}version 1\n").as_bytes());
        assert_eq!(login, whole(&format!("{name}{output}")));
        assert_eq!(errors.len(), 3);
    }

    #[test]
    fn a_name_is_only_shown_when_nothing_speaks_against_it() {
        for block in [
            "login {\nshow-last-name nno\n}",
            "login {\nshow-lastname no\n}",
            "login {\nprogram \"mine\"\ncontract \"login 2\"\n}",
            "login {\n}\nlogin {\nshow-last-name no\n}",
            "login",
            "login \"mine\" {\n}",
        ] {
            assert_eq!(partly(block).0, Login::in_doubt(), "{block}");
        }
        for file in ["login {\nshow-last-name no\n", "\u{0}", ""] {
            let (login, errors) = read(file.as_bytes());
            assert_eq!(login.shows_last_name, file.is_empty(), "{file}");
            assert_eq!(errors.len(), 1);
        }
        let (login, _) = read(b"login {\nshow-last-name no\n}\n");
        assert_eq!(login, Login::in_doubt());
    }

    #[test]
    fn a_mistake_is_said_with_its_place() {
        assert_eq!(
            partly("login {\ncontract \"plain\"\n}").1,
            [format!("3:10: {CONTRACT}")]
        );
        assert_eq!(
            partly("login {\n}\nlogin {\n}").1,
            ["4:1: `login` is set twice; the first time is on line 2"]
        );
        assert_eq!(
            partly("login {\nrestarts 3\n}").1,
            ["3:1: a `login` block has no setting `restarts`"]
        );
    }
}

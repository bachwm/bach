use std::os::unix::net::UnixStream;
use std::time::Duration;

use super::Server;
use super::capturing::lit;
use super::dmas::offer;
use super::pointed::StandIn;
use super::wire::{Wire, globals_with_versions, words};

const PAGE: &str = include_str!("../../../../docs/interfaces.md");
const TABLE: &str = "| Interface | Version | When | Sandboxed apps | What it is for |";
const VARIABLES: &str = "| Variable | Value | Meaning |";
const WHENS: [&str; 5] = [
    "always",
    "screen on the desktop",
    "real screens",
    "graphics card",
    "window manager",
];

pub(super) type Offered = (String, u32);

#[derive(Clone)]
pub(super) struct Row {
    pub(super) global: Offered,
    pub(super) when: String,
    pub(super) sandboxed: bool,
}

fn rows(page: &str) -> Vec<Row> {
    let mut lines = page.lines().skip_while(|line| *line != TABLE);
    assert!(lines.next().is_some(), "the page has no table of globals");
    let rows: Vec<Row> = lines
        .skip(1)
        .take_while(|line| line.starts_with('|'))
        .map(row)
        .collect();
    assert!(rows.iter().all(|row| WHENS.contains(&row.when.as_str())));
    rows
}

fn row(line: &str) -> Row {
    let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
    let [name, version, when, sandboxed, _] = cells[..] else {
        panic!("a row with {} cells: {line}", cells.len());
    };
    Row {
        global: (name.trim_matches('`').to_string(), version.parse().unwrap()),
        when: when.to_string(),
        sandboxed: match sandboxed {
            "yes" => true,
            "no" => false,
            other => panic!("{other} is neither yes nor no: {line}"),
        },
    }
}

pub(super) fn documented(wanted: impl Fn(&Row) -> bool) -> Vec<Offered> {
    let mut found: Vec<Offered> = rows(PAGE)
        .into_iter()
        .filter(wanted)
        .map(|row| row.global)
        .collect();
    found.sort();
    found
}

pub(super) fn told(
    server: &mut Server,
    welcome: fn(&mut Server, UnixStream) -> Result<(), String>,
) -> Vec<Offered> {
    let (ours, theirs) = UnixStream::pair().unwrap();
    theirs
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    welcome(server, ours).unwrap();
    let mut wire = Wire {
        socket: theirs,
        next: 2,
    };
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let events = wire.read(server);
    let mut found: Vec<Offered> = globals_with_versions(&events, registry)
        .into_iter()
        .map(|(_, interface, version)| (interface, version))
        .collect();
    found.sort();
    found
}

fn takes_from_a_card(server: &mut Server) {
    server.takes_card_pictures(offer()).unwrap();
    server.takes_points(Some(Box::new(StandIn::default())));
}

pub(super) fn with_everything() -> Server {
    let mut server = Server::for_real_screens().unwrap();
    server.outputs(&[lit(1, "DP-1", 0)]);
    takes_from_a_card(&mut server);
    server
}

#[test]
fn the_page_of_interfaces_lists_each_global_an_app_is_told_with_its_version() {
    let mut server = with_everything();
    assert_eq!(
        told(&mut server, Server::welcome),
        documented(|row| row.when != "window manager")
    );
}

#[test]
fn the_page_of_interfaces_says_which_globals_a_sandboxed_app_is_told() {
    let mut server = with_everything();
    assert_eq!(
        told(&mut server, Server::welcome_sandboxed),
        documented(|row| row.sandboxed)
    );
}

#[test]
fn a_login_program_is_told_what_a_sandboxed_app_is_told_and_of_the_lock_and_nothing_else() {
    let mut server = Server::for_a_login().unwrap();
    server.outputs(&[lit(1, "DP-1", 0)]);
    takes_from_a_card(&mut server);
    let welcome = |server: &mut Server, stream| server.welcome_login_program(stream).map(drop);
    let lock = "ext_session_lock_manager_v1";
    assert_eq!(
        told(&mut server, welcome),
        documented(|row| row.sandboxed || row.global.0 == lock)
    );
    let welcome = |server: &mut Server, stream| server.welcome_lock_program(stream).map(drop);
    assert_eq!(
        told(&mut with_everything(), welcome),
        documented(|row| row.when != "window manager" && !row.global.0.contains("data_control"))
    );
}

#[test]
fn the_page_of_interfaces_says_what_only_the_window_manager_is_told() {
    let mut server = with_everything();
    assert_eq!(
        told(&mut server, Server::welcome_window_manager),
        documented(|_| true)
    );
}

#[test]
fn the_page_of_interfaces_says_when_each_global_is_there() {
    let when = |words: &'static str| move |row: &Row| row.when == words || row.when == "always";
    let mut server = Server::new().unwrap();
    assert_eq!(
        told(&mut server, Server::welcome),
        documented(when("always"))
    );
    server.outputs(&[lit(1, "DP-1", 0)]);
    assert_eq!(
        told(&mut server, Server::welcome),
        documented(when("screen on the desktop"))
    );
    let mut server = Server::new().unwrap();
    takes_from_a_card(&mut server);
    assert_eq!(
        told(&mut server, Server::welcome),
        documented(when("graphics card"))
    );
    let mut server = Server::for_real_screens().unwrap();
    assert_eq!(
        told(&mut server, Server::welcome),
        documented(when("real screens"))
    );
}

#[test]
fn the_page_of_interfaces_names_each_variable_a_program_is_told_and_no_other() {
    let mut lines = PAGE.lines().skip_while(|line| *line != VARIABLES);
    assert!(lines.next().is_some(), "the page has no table of variables");
    let mut found: Vec<(&str, &str)> = lines
        .skip(1)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let [name, value, _] = cells[..] else {
                panic!("a row with {} cells: {line}", cells.len());
            };
            (name.trim_matches('`'), value)
        })
        .collect();
    let changing = ["WAYLAND_DISPLAY", "DISPLAY", crate::starter::CONTROL_SOCKET];
    for name in changing {
        let row = found.iter().find(|(known, _)| *known == name);
        assert!(row.unwrap().1.starts_with("such as "), "{row:?}");
    }
    found.retain(|(name, _)| !changing.contains(name));
    found.sort_unstable();
    let fixed: Vec<(&str, String)> = found
        .into_iter()
        .map(|(name, value)| (name, value.trim_matches('`').to_string()))
        .collect();
    let mut told: Vec<(&str, String)> = crate::starter::TOLD
        .into_iter()
        .chain([crate::starter::UNLESS_SET])
        .map(|(name, value)| (name, value.to_string()))
        .collect();
    told.sort_unstable();
    assert_eq!(fixed, told);
}

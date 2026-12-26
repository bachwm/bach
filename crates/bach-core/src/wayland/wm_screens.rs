use bach_model::{PlaceId, Point, Size, Spot};

use super::lifecycle::server;
use super::managers::{
    Heard, MANAGE_FINISH, MANAGE_START, OUTPUT, POSITION, REMOVED, RENDER_FINISH, Wm, of, text_of,
};
use super::wire::hears_all;
use super::wm::VERSION;
use super::*;

const IDENTITY: u32 = 3;
const GIVEN_NAME: u32 = 4;
const HELD: u32 = 5;
const LIT: u32 = 6;

fn spot(place: u64, x: i32) -> Spot {
    Spot {
        place: PlaceId(place),
        at: Point { x, y: 0 },
        size: Size {
            width: 1920,
            height: 1080,
        },
    }
}

fn both() -> Vec<Spot> {
    vec![spot(1, 0), spot(2, 1920)]
}

fn monitors(second: Option<&str>) -> Vec<Monitor> {
    vec![
        Monitor {
            place: 1,
            own: "DEL-U2720Q-7XYZ".to_string(),
            given: Some("big".to_string()),
        },
        Monitor {
            place: 2,
            own: "GSM-LG-1234".to_string(),
            given: second.map(str::to_string),
        },
    ]
}

pub(super) fn plugged(server: &mut Server, lit: &[Spot], held: &[u64], second: Option<&str>) {
    server.monitors(&monitors(second), held);
    server.screens(lit);
    server.screens_settled();
}

fn texts(heard: &Heard, object: u32, opcode: u32) -> Vec<String> {
    of(heard, object, opcode)
        .iter()
        .filter_map(|body| text_of(body))
        .collect()
}

fn rounds_end(wm: &mut Wm, server: &mut Server) {
    wm.finish(server, MANAGE_FINISH);
    wm.finish(server, RENDER_FINISH);
}

fn taken(server: &mut Server) -> (Wm, Vec<u32>, Heard) {
    plugged(server, &both(), &[], None);
    let (mut wm, heard) = Wm::binds(server);
    let outputs = wm.made(&heard, OUTPUT);
    assert_eq!(outputs.len(), 2);
    rounds_end(&mut wm, server);
    (wm, outputs, heard)
}

#[test]
fn each_screen_says_once_which_monitor_it_is_and_its_name_before_its_position() {
    let mut server = server();
    let (_, outputs, heard) = taken(&mut server);
    assert_eq!(texts(&heard, outputs[0], IDENTITY), ["DEL-U2720Q-7XYZ"]);
    assert_eq!(texts(&heard, outputs[0], GIVEN_NAME), ["big"]);
    assert_eq!(texts(&heard, outputs[1], IDENTITY), ["GSM-LG-1234"]);
    assert_eq!(texts(&heard, outputs[1], GIVEN_NAME), [""]);
    for output in outputs {
        let order: Vec<u32> = heard
            .iter()
            .filter(|(from, _, _)| *from == output)
            .map(|(_, code, _)| *code)
            .collect();
        assert_eq!(order.first(), Some(&IDENTITY), "{order:?}");
        assert_eq!(order.get(1), Some(&GIVEN_NAME), "{order:?}");
    }
}

#[test]
fn a_new_given_name_is_told_at_the_start_of_the_next_manage_round() {
    let mut server = server();
    let (mut wm, outputs, _) = taken(&mut server);
    plugged(&mut server, &both(), &[], Some("side"));
    let heard = wm.heard(&mut server);
    assert_eq!(texts(&heard, outputs[1], GIVEN_NAME), ["side"]);
    assert!(of(&heard, outputs[1], IDENTITY).is_empty());
    assert!(of(&heard, outputs[0], GIVEN_NAME).is_empty());
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    let start = heard
        .iter()
        .position(|(from, code, _)| *from == wm.manager && *code == MANAGE_START);
    let named = heard
        .iter()
        .position(|(from, code, _)| *from == outputs[1] && *code == GIVEN_NAME);
    assert!(named < start, "{heard:?}");
}

#[test]
fn a_screen_whose_monitor_blips_keeps_its_object_held_and_lit_again() {
    let mut server = server();
    let (mut wm, outputs, _) = taken(&mut server);
    plugged(&mut server, &[spot(1, 0)], &[2], None);
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, outputs[1], HELD).len(), 1);
    assert!(of(&heard, outputs[1], REMOVED).is_empty());
    assert!(of(&heard, outputs[0], HELD).is_empty());
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    rounds_end(&mut wm, &mut server);
    plugged(&mut server, &both(), &[], None);
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, outputs[1], LIT).len(), 1);
    assert!(of(&heard, outputs[1], POSITION).is_empty());
    assert!(wm.made(&heard, OUTPUT).is_empty());
    assert!(of(&heard, outputs[1], REMOVED).is_empty());
}

#[test]
fn a_held_screen_that_comes_back_elsewhere_is_told_its_new_position() {
    let mut server = server();
    let (mut wm, outputs, _) = taken(&mut server);
    plugged(&mut server, &[spot(1, 0)], &[2], None);
    rounds_end(&mut wm, &mut server);
    plugged(&mut server, &[spot(1, 0), spot(2, 2560)], &[], None);
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, outputs[1], LIT).len(), 1);
    assert_eq!(of(&heard, outputs[1], POSITION).len(), 1);
}

#[test]
fn a_held_screen_is_removed_when_its_grace_period_ends() {
    let mut server = server();
    let (mut wm, outputs, _) = taken(&mut server);
    plugged(&mut server, &[spot(1, 0)], &[2], None);
    rounds_end(&mut wm, &mut server);
    plugged(&mut server, &[spot(1, 0)], &[], None);
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, outputs[1], REMOVED).len(), 1);
    assert!(of(&heard, outputs[1], LIT).is_empty());
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
}

#[test]
fn a_screen_held_before_the_window_manager_came_is_not_told() {
    let mut server = server();
    plugged(&mut server, &[spot(1, 0)], &[2], None);
    let (wm, heard) = Wm::binds(&mut server);
    assert_eq!(wm.made(&heard, OUTPUT).len(), 1);
}

#[test]
fn a_screen_held_during_a_round_is_told_in_the_next() {
    let mut server = server();
    let (mut wm, outputs, _) = taken(&mut server);
    plugged(&mut server, &both(), &[], Some("side"));
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    plugged(&mut server, &[spot(1, 0)], &[2], Some("side"));
    let heard = wm.heard(&mut server);
    assert!(of(&heard, outputs[1], HELD).is_empty());
    assert_eq!(wm.says(&heard, MANAGE_START), 0);
    wm.finish(&mut server, MANAGE_FINISH);
    let heard = wm.finish(&mut server, RENDER_FINISH);
    assert_eq!(of(&heard, outputs[1], HELD).len(), 1);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
}

#[test]
fn a_held_screen_that_keeps_its_spot_is_held_and_lit_again() {
    let mut server = server();
    let (mut wm, outputs, _) = taken(&mut server);
    plugged(&mut server, &both(), &[2], None);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(of(&heard, outputs[1], HELD).len(), 1);
    assert!(of(&heard, outputs[1], LIT).is_empty());
    assert!(of(&heard, outputs[1], REMOVED).is_empty());
    assert!(of(&heard, outputs[0], HELD).is_empty());
    rounds_end(&mut wm, &mut server);
    plugged(&mut server, &both(), &[], None);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(of(&heard, outputs[1], LIT).len(), 1);
    assert!(of(&heard, outputs[1], POSITION).is_empty());
    assert!(wm.made(&heard, OUTPUT).is_empty());
    rounds_end(&mut wm, &mut server);
    plugged(&mut server, &both(), &[2], None);
    rounds_end(&mut wm, &mut server);
    plugged(&mut server, &[spot(1, 0)], &[], None);
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, outputs[1], REMOVED).len(), 1);
}

#[test]
fn a_window_manager_that_comes_while_a_screen_is_held_in_its_spot_gets_no_object_for_it() {
    let mut server = server();
    plugged(&mut server, &both(), &[2], None);
    let (wm, heard) = Wm::binds(&mut server);
    assert_eq!(wm.made(&heard, OUTPUT).len(), 1);
}

#[test]
fn a_monitor_whose_own_name_comes_late_is_told_it_on_the_same_screen() {
    let mut server = server();
    let mut late = monitors(None);
    late[1].own = "DP-2".to_string();
    server.monitors(&late, &[]);
    server.screens(&both());
    server.screens_settled();
    let (mut wm, heard) = Wm::binds(&mut server);
    let outputs = wm.made(&heard, OUTPUT);
    assert_eq!(texts(&heard, outputs[1], IDENTITY), ["DP-2"]);
    rounds_end(&mut wm, &mut server);
    plugged(&mut server, &both(), &[], None);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(texts(&heard, outputs[1], IDENTITY), ["GSM-LG-1234"]);
    assert_eq!(texts(&heard, outputs[1], GIVEN_NAME), [""]);
    assert!(of(&heard, outputs[0], IDENTITY).is_empty());
    assert!(wm.made(&heard, OUTPUT).is_empty());
}

#[test]
fn lit_screens_keep_their_names_when_held_places_fill_the_list() {
    let mut server = server();
    let mut all: Vec<Monitor> = (3..=18)
        .map(|place| Monitor {
            place,
            own: format!("GONE-{place}"),
            given: None,
        })
        .collect();
    all.extend(monitors(None));
    let held: Vec<u64> = (3..=18).collect();
    server.monitors(&all, &held);
    server.screens(&both());
    server.screens_settled();
    let (wm, heard) = Wm::binds(&mut server);
    let outputs = wm.made(&heard, OUTPUT);
    assert_eq!(texts(&heard, outputs[0], IDENTITY), ["DEL-U2720Q-7XYZ"]);
    assert_eq!(texts(&heard, outputs[1], IDENTITY), ["GSM-LG-1234"]);
}

#[test]
fn a_new_name_and_a_move_together_bring_one_manage_round() {
    let mut server = server();
    let (mut wm, outputs, _) = taken(&mut server);
    plugged(&mut server, &[spot(1, 0), spot(2, 2560)], &[], Some("side"));
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(texts(&heard, outputs[1], GIVEN_NAME), ["side"]);
    assert_eq!(of(&heard, outputs[1], POSITION).len(), 1);
    wm.finish(&mut server, MANAGE_FINISH);
    let mut heard = wm.finish(&mut server, RENDER_FINISH);
    heard.extend(wm.heard(&mut server));
    assert_eq!(wm.says(&heard, MANAGE_START), 0);
}

const MAIN_OUTPUT: u32 = 10;

fn main_told(wm: &Wm, heard: &Heard) -> Vec<u32> {
    let start = heard
        .iter()
        .position(|(from, code, _)| *from == wm.manager && *code == MANAGE_START);
    let told = heard
        .iter()
        .rposition(|(from, code, _)| *from == wm.manager && *code == MAIN_OUTPUT);
    assert!(told.is_none() || told < start, "{heard:?}");
    wm.made(heard, MAIN_OUTPUT)
}

fn pointer(server: &Server) -> (i64, i64) {
    let at = server.hands.input().pointer();
    (at.x / bach_model::UNIT, at.y / bach_model::UNIT)
}

#[test]
fn a_window_manager_is_told_the_main_screen_after_the_screens_and_before_the_round() {
    let mut server = server();
    plugged(&mut server, &[spot(1, 0)], &[], None);
    let (mut wm, heard) = Wm::binds_as(&mut server, VERSION);
    let first = wm.made(&heard, OUTPUT)[0];
    assert_eq!(main_told(&wm, &heard), [first]);
    rounds_end(&mut wm, &mut server);

    server.wants_main(&[PlaceId(2)]);
    plugged(&mut server, &both(), &[], None);
    let heard = wm.heard(&mut server);
    let second = wm.made(&heard, OUTPUT)[0];
    assert_eq!(main_told(&wm, &heard), [second]);
    let made = heard
        .iter()
        .position(|(from, code, _)| *from == wm.manager && *code == OUTPUT);
    let told = heard
        .iter()
        .position(|(from, code, _)| *from == wm.manager && *code == MAIN_OUTPUT);
    assert!(made < told);
    rounds_end(&mut wm, &mut server);

    plugged(&mut server, &[spot(1, 0)], &[], None);
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, second, REMOVED).len(), 1);
    assert_eq!(main_told(&wm, &heard), [first]);
    rounds_end(&mut wm, &mut server);

    plugged(&mut server, &[], &[], None);
    let heard = wm.heard(&mut server);
    assert_eq!(main_told(&wm, &heard), [0]);
}

#[test]
fn a_window_manager_of_an_older_version_is_not_told_the_main_screen() {
    let mut server = server();
    plugged(&mut server, &both(), &[], None);
    let (mut wm, heard) = Wm::binds_as(&mut server, 2);
    assert_eq!(wm.says(&heard, MAIN_OUTPUT), 0);
    rounds_end(&mut wm, &mut server);
    server.wants_main(&[PlaceId(2)]);
    server.screens_settled();
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MAIN_OUTPUT), 0);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
}

#[test]
fn the_pointer_begins_on_the_main_screen_until_the_first_round_is_finished() {
    let mut server = server();
    server.awaits_a_manager(true);
    plugged(&mut server, &[spot(1, 0)], &[], None);
    server.pointer_to(10.0, 10.0);
    server.wants_main(&[PlaceId(2)]);
    plugged(&mut server, &both(), &[], None);
    assert_eq!(pointer(&server), (2880, 540));

    server.pointer_to(20.0, 20.0);
    let (first, _) = Wm::binds(&mut server);
    assert_eq!(pointer(&server), (2880, 540));
    server.pointer_to(30.0, 30.0);
    drop(first);
    hears_all(&mut server);

    let (mut second, _) = Wm::binds(&mut server);
    assert_eq!(pointer(&server), (2880, 540));
    second.finish(&mut server, MANAGE_FINISH);
    server.pointer_to(40.0, 40.0);
    second.finish(&mut server, RENDER_FINISH);
    drop(second);
    hears_all(&mut server);
    let (mut third, _) = Wm::binds(&mut server);
    rounds_end(&mut third, &mut server);
    server.wants_main(&[PlaceId(1)]);
    server.screens_settled();
    assert_eq!(pointer(&server), (40, 40));
}

#[test]
fn the_pointer_stays_where_the_first_round_was_told_the_main_screen_is() {
    let mut server = server();
    server.awaits_a_manager(true);
    server.wants_main(&[PlaceId(2)]);
    plugged(&mut server, &[spot(1, 0)], &[], None);
    let (mut wm, heard) = Wm::binds_as(&mut server, VERSION);
    let panel = wm.made(&heard, OUTPUT)[0];
    assert_eq!(main_told(&wm, &heard), [panel]);
    plugged(&mut server, &both(), &[], None);
    assert_eq!(pointer(&server), (960, 540));
    server.wants_main(&[PlaceId(1)]);
    server.wants_main(&[PlaceId(2)]);
    assert_eq!(pointer(&server), (960, 540));
    rounds_end(&mut wm, &mut server);
    assert_eq!(pointer(&server), (960, 540));
}

#[test]
fn a_locked_session_keeps_the_pointer_where_it_is_when_the_main_screen_changes() {
    let mut server = server();
    server.awaits_a_manager(true);
    plugged(&mut server, &both(), &[], None);
    assert_eq!(pointer(&server), (960, 540));
    server.offers_lock();
    server.locks();
    server.wants_main(&[PlaceId(2)]);
    plugged(&mut server, &both(), &[], None);
    assert_eq!(server.main_screen(), Some(PlaceId(2)));
    assert_eq!(pointer(&server), (960, 540));
    let (_wm, _) = Wm::binds(&mut server);
    assert_eq!(pointer(&server), (960, 540));
}

#[test]
fn at_the_login_screen_the_pointer_goes_along_until_the_first_key() {
    let mut server = Server::for_a_login().unwrap();
    server.locks();
    plugged(&mut server, &[spot(1, 0)], &[], None);
    server.wants_main(&[PlaceId(2)]);
    plugged(&mut server, &both(), &[], None);
    assert_eq!(pointer(&server), (2880, 540));
    server.key(30, true);
    server.wants_main(&[PlaceId(1)]);
    assert_eq!(pointer(&server), (2880, 540));
}

#[test]
fn without_a_window_manager_the_pointer_goes_along_until_somebody_uses_the_computer() {
    let mut server = server();
    server.awaits_a_manager(false);
    plugged(&mut server, &[spot(1, 0)], &[], None);
    server.wants_main(&[PlaceId(2)]);
    plugged(&mut server, &both(), &[], None);
    assert_eq!(pointer(&server), (2880, 540));
    server.wants_main(&[PlaceId(1)]);
    assert_eq!(pointer(&server), (960, 540));
    server.key(30, true);
    server.wants_main(&[PlaceId(2)]);
    assert_eq!(pointer(&server), (960, 540));

    server.awaits_a_manager(true);
    let (mut wm, _) = Wm::binds(&mut server);
    rounds_end(&mut wm, &mut server);
    assert_eq!(pointer(&server), (960, 540));
}

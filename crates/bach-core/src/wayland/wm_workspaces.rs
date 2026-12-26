use bach_model::{NAME_BYTES, PlaceId, Point, Size, Spot, WORKSPACE_ASKS, WORKSPACES};

use super::lifecycle::server;
use super::managers::{Heard, MANAGE_FINISH, OUTPUT, RENDER_FINISH, Wm, of, text_of};
use super::outputs::tests::lit;
use super::toplevels::events;
use super::wire::{Wire, bind, error, globals, hears_all, text, word, words};
use super::*;

const STOP: u32 = 0;
const GET_WORKSPACE: u32 = 5;
const SET_NAME: u32 = 1;
const SET_NUMBER: u32 = 2;
const SET_OUTPUT: u32 = 3;
const SET_STATE: u32 = 4;
const DESTROY: u32 = 0;
const TOO_MANY_WORKSPACES: u32 = 7;
const INVALID_WORKSPACE: u32 = 8;
const SEQUENCE: u32 = 0;

const GROUP: u32 = 0;
const WORKSPACE: u32 = 1;
const DONE: u32 = 2;
const OUTPUT_ENTER: u32 = 1;
const OUTPUT_LEAVE: u32 = 2;
const WORKSPACE_ENTER: u32 = 3;
const WORKSPACE_LEAVE: u32 = 4;
const GROUP_REMOVED: u32 = 5;
const NAME: u32 = 1;
const COORDINATES: u32 = 2;
const STATE: u32 = 3;
const CAPABILITIES: u32 = 4;
const REMOVED: u32 = 5;
const BAR_STOP: u32 = 1;
const FINISHED: u32 = 3;

fn spot(place: u64, x: i32) -> Spot {
    Spot {
        place: PlaceId(place),
        at: Point { x, y: 0 },
        size: Size {
            width: 1024,
            height: 768,
        },
    }
}

fn shown(place: u64, x: i32) -> outputs::Lit {
    let mut shown = lit(place, &format!("DP-{place}"));
    shown.at = Point { x, y: 0 };
    shown
}

fn plugged(server: &mut Server, places: &[u64]) {
    let monitors: Vec<Monitor> = places
        .iter()
        .map(|place| Monitor {
            place: *place,
            own: format!("DEL-U2720Q-{place}"),
            given: None,
        })
        .collect();
    let spots: Vec<Spot> = places
        .iter()
        .zip(0..)
        .map(|(place, at)| spot(*place, at * 1024))
        .collect();
    let lit: Vec<outputs::Lit> = places
        .iter()
        .zip(0..)
        .map(|(place, at)| shown(*place, at * 1024))
        .collect();
    server.monitors(&monitors, &[]);
    server.screens_and_outputs(Some(&spots), Some(&lit));
    server.screens_settled();
}

struct Bar {
    wire: Wire,
    registry: u32,
    manager: u32,
    outputs: Vec<u32>,
    found: Vec<(u32, String)>,
}

impl Bar {
    fn binds(server: &mut Server, outputs_first: bool) -> (Bar, Heard) {
        let mut wire = Wire::new(server);
        let registry = wire.id();
        wire.send(1, 1, &words(&[registry]));
        let found = globals(&wire.read(server), registry);
        let mut bar = Bar {
            wire,
            registry,
            manager: 0,
            outputs: Vec::new(),
            found: found.clone(),
        };
        if outputs_first {
            bar.binds_outputs(&found);
        }
        let (name, _) = found
            .iter()
            .find(|(_, interface)| interface == "ext_workspace_manager_v1")
            .unwrap();
        bar.manager = bar.wire.id();
        bar.wire.send(
            registry,
            0,
            &bind(*name, "ext_workspace_manager_v1", 1, bar.manager),
        );
        let heard = bar.heard(server);
        (bar, heard)
    }

    fn binds_outputs(&mut self, found: &[(u32, String)]) {
        for (name, _) in found.iter().filter(|(_, found)| found == "wl_output") {
            let output = self.wire.id();
            self.wire
                .send(self.registry, 0, &bind(*name, "wl_output", 4, output));
            self.outputs.push(output);
        }
    }

    fn heard(&mut self, server: &mut Server) -> Heard {
        events(&self.wire.read(server))
    }

    fn made(&self, heard: &Heard, opcode: u32) -> Vec<u32> {
        heard
            .iter()
            .filter(|(from, code, _)| *from == self.manager && *code == opcode)
            .map(|(_, _, body)| word(body, 0))
            .collect()
    }

    fn dones(&self, heard: &Heard) -> usize {
        heard
            .iter()
            .filter(|(from, code, _)| *from == self.manager && *code == DONE)
            .count()
    }
}

fn entered(heard: &Heard, group: u32, opcode: u32) -> Vec<u32> {
    of(heard, group, opcode)
        .iter()
        .map(|body| word(body, 0))
        .collect()
}

fn words_of(heard: &Heard, object: u32, opcode: u32) -> Vec<Vec<u32>> {
    of(heard, object, opcode)
        .iter()
        .map(|body| {
            let length = word(body, 0) as usize;
            (0..length / 4).map(|at| word(body, 4 + at * 4)).collect()
        })
        .collect()
}

fn names(heard: &Heard, object: u32) -> Vec<String> {
    of(heard, object, NAME)
        .iter()
        .map(|body| text_of(body).unwrap_or_default())
        .collect()
}

fn at(heard: &Heard, object: u32, opcode: u32) -> usize {
    heard
        .iter()
        .position(|(from, code, _)| *from == object && *code == opcode)
        .unwrap()
}

struct Taken {
    wm: Wm,
    outputs: Vec<u32>,
}

fn taken(server: &mut Server) -> Taken {
    let (mut wm, heard) = Wm::binds(server);
    let outputs = wm.made(&heard, OUTPUT);
    wm.finish(server, MANAGE_FINISH);
    Taken { wm, outputs }
}

impl Taken {
    fn workspace(&mut self) -> u32 {
        let workspace = self.wm.wire.id();
        self.wm
            .wire
            .send(self.wm.manager, GET_WORKSPACE, &words(&[workspace]));
        workspace
    }

    fn says(&mut self, workspace: u32, opcode: u32, args: &[u8]) {
        self.wm.wire.send(workspace, opcode, args);
    }

    fn named(&mut self, name: &str, number: u32, output: u32, state: u32) -> u32 {
        let workspace = self.workspace();
        self.says(workspace, SET_NAME, &text(name));
        self.says(workspace, SET_NUMBER, &words(&[number]));
        self.says(workspace, SET_OUTPUT, &words(&[output]));
        self.says(workspace, SET_STATE, &words(&[state]));
        workspace
    }

    fn rounds(&mut self, server: &mut Server) {
        self.wm.wire.send(self.wm.manager, 3, &[]);
        self.wm.heard(server);
        self.wm.finish(server, MANAGE_FINISH);
    }

    fn error(&mut self, server: &mut Server) -> Option<(u32, String)> {
        hears_all(server);
        let _ = server.flush();
        error(&self.wm.wire.ended().0)
    }
}

#[test]
fn a_bar_is_told_one_group_for_each_lit_screen_with_its_outputs_then_done() {
    let mut server = server();
    plugged(&mut server, &[1, 2]);
    let (bar, heard) = Bar::binds(&mut server, true);
    let groups = bar.made(&heard, GROUP);
    assert_eq!(groups.len(), 2);
    assert_eq!(entered(&heard, groups[0], OUTPUT_ENTER), [bar.outputs[0]]);
    assert_eq!(entered(&heard, groups[1], OUTPUT_ENTER), [bar.outputs[1]]);
    assert_eq!(of(&heard, groups[0], 0), [words(&[0])]);
    assert!(bar.made(&heard, WORKSPACE).is_empty());
    assert_eq!(bar.dones(&heard), 1);
    assert_eq!(
        heard.last().map(|(from, code, _)| (*from, *code)),
        Some((bar.manager, DONE))
    );
}

#[test]
fn a_bar_with_no_screen_and_no_workspace_is_told_done() {
    let mut server = server();
    let (bar, heard) = Bar::binds(&mut server, false);
    assert!(bar.made(&heard, GROUP).is_empty());
    assert_eq!(bar.dones(&heard), 1);
}

#[test]
fn an_output_a_bar_binds_later_enters_its_group() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let (mut bar, heard) = Bar::binds(&mut server, false);
    let groups = bar.made(&heard, GROUP);
    assert!(entered(&heard, groups[0], OUTPUT_ENTER).is_empty());
    let found = bar.found.clone();
    bar.binds_outputs(&found);
    let heard = bar.heard(&mut server);
    assert_eq!(entered(&heard, groups[0], OUTPUT_ENTER), [bar.outputs[0]]);
    assert_eq!(bar.dones(&heard), 1);
}

#[test]
fn a_workspace_reaches_bars_with_its_name_number_screen_and_state_only_once_its_round_ends() {
    let mut server = server();
    plugged(&mut server, &[1, 2]);
    let (mut bar, heard) = Bar::binds(&mut server, true);
    let groups = bar.made(&heard, GROUP);
    let mut wm = taken(&mut server);
    let second = wm.outputs[1];
    wm.named("web", 2, second, 1 | 2);
    hears_all(&mut server);
    assert!(bar.heard(&mut server).is_empty());
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    let made = bar.made(&heard, WORKSPACE);
    assert_eq!(made.len(), 1);
    let workspace = made[0];
    assert_eq!(names(&heard, workspace), ["web"]);
    assert_eq!(words_of(&heard, workspace, COORDINATES), [vec![2]]);
    assert_eq!(of(&heard, workspace, STATE), [words(&[1 | 2])]);
    assert_eq!(of(&heard, workspace, CAPABILITIES), [words(&[0])]);
    assert_eq!(entered(&heard, groups[1], WORKSPACE_ENTER), [workspace]);
    assert!(entered(&heard, groups[0], WORKSPACE_ENTER).is_empty());
    assert_eq!(bar.dones(&heard), 1);
    assert!(at(&heard, workspace, NAME) < at(&heard, groups[1], WORKSPACE_ENTER));
    assert_eq!(
        heard.last().map(|(from, code, _)| (*from, *code)),
        Some((bar.manager, DONE))
    );
}

#[test]
fn a_bar_that_binds_later_is_told_every_workspace_as_it_stands() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let mut wm = taken(&mut server);
    let first = wm.outputs[0];
    wm.named("mail", 1, first, 0);
    wm.wm.finish(&mut server, RENDER_FINISH);
    let (bar, heard) = Bar::binds(&mut server, true);
    let groups = bar.made(&heard, GROUP);
    let made = bar.made(&heard, WORKSPACE);
    assert_eq!(names(&heard, made[0]), ["mail"]);
    assert_eq!(entered(&heard, groups[0], WORKSPACE_ENTER), made);
    assert_eq!(bar.dones(&heard), 1);
}

#[test]
fn only_what_changed_is_told_again_and_nothing_when_nothing_changed() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let (mut bar, _) = Bar::binds(&mut server, true);
    let mut wm = taken(&mut server);
    let first = wm.outputs[0];
    let space = wm.named("one", 1, first, 1);
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    let workspace = bar.made(&heard, WORKSPACE)[0];
    wm.rounds(&mut server);
    wm.says(space, SET_NAME, &text("one"));
    wm.says(space, SET_STATE, &words(&[2]));
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    assert!(names(&heard, workspace).is_empty());
    assert!(of(&heard, workspace, COORDINATES).is_empty());
    assert_eq!(of(&heard, workspace, STATE), [words(&[2])]);
    assert_eq!(bar.dones(&heard), 1);
    wm.rounds(&mut server);
    wm.wm.finish(&mut server, RENDER_FINISH);
    assert!(bar.heard(&mut server).is_empty());
}

#[test]
fn of_two_workspaces_with_one_number_on_one_screen_the_later_gets_the_first_free_one() {
    let mut server = server();
    plugged(&mut server, &[1, 2]);
    let (mut bar, _) = Bar::binds(&mut server, true);
    let mut wm = taken(&mut server);
    let (first, second) = (wm.outputs[0], wm.outputs[1]);
    wm.named("a", 3, first, 0);
    wm.named("b", 3, first, 0);
    wm.named("c", 3, second, 0);
    let unnumbered = wm.workspace();
    wm.says(unnumbered, SET_NUMBER, &words(&[0]));
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    let made = bar.made(&heard, WORKSPACE);
    let numbers: Vec<Vec<Vec<u32>>> = made
        .iter()
        .map(|workspace| words_of(&heard, *workspace, COORDINATES))
        .collect();
    assert_eq!(
        numbers,
        [vec![vec![3]], vec![vec![1]], vec![vec![3]], vec![vec![]]]
    );
}

#[test]
fn a_workspace_whose_screen_goes_leaves_its_group_before_the_group_is_removed_and_comes_back_with_it()
 {
    let mut server = server();
    plugged(&mut server, &[1, 2]);
    let (mut bar, heard) = Bar::binds(&mut server, true);
    let groups = bar.made(&heard, GROUP);
    let mut wm = taken(&mut server);
    let second = wm.outputs[1];
    wm.named("chat", 1, second, 0);
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    let workspace = bar.made(&heard, WORKSPACE)[0];
    plugged(&mut server, &[1]);
    let heard = bar.heard(&mut server);
    assert_eq!(entered(&heard, groups[1], WORKSPACE_LEAVE), [workspace]);
    assert_eq!(of(&heard, groups[1], GROUP_REMOVED).len(), 1);
    assert!(at(&heard, groups[1], WORKSPACE_LEAVE) < at(&heard, groups[1], GROUP_REMOVED));
    assert!(of(&heard, workspace, REMOVED).is_empty());
    assert_eq!(bar.dones(&heard), 1);
    plugged(&mut server, &[1, 2]);
    let heard = bar.heard(&mut server);
    let back = bar.made(&heard, GROUP);
    assert_eq!(back.len(), 1);
    assert_eq!(entered(&heard, back[0], WORKSPACE_ENTER), [workspace]);
}

#[test]
fn a_destroyed_workspace_is_removed_from_bars_once_the_next_render_round_ends() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let (mut bar, heard) = Bar::binds(&mut server, true);
    let groups = bar.made(&heard, GROUP);
    let mut wm = taken(&mut server);
    let first = wm.outputs[0];
    let space = wm.named("gone", 1, first, 0);
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    let workspace = bar.made(&heard, WORKSPACE)[0];
    wm.says(space, DESTROY, &[]);
    hears_all(&mut server);
    assert!(bar.heard(&mut server).is_empty());
    wm.rounds(&mut server);
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    assert_eq!(entered(&heard, groups[0], WORKSPACE_LEAVE), [workspace]);
    assert_eq!(of(&heard, workspace, REMOVED).len(), 1);
    assert_eq!(bar.dones(&heard), 1);
}

#[test]
fn when_the_window_manager_goes_its_workspaces_go_and_what_its_open_round_made_never_shows() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let (mut bar, _) = Bar::binds(&mut server, true);
    let mut wm = taken(&mut server);
    let first = wm.outputs[0];
    wm.named("kept", 1, first, 0);
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    let workspace = bar.made(&heard, WORKSPACE)[0];
    wm.rounds(&mut server);
    wm.named("never", 2, first, 0);
    wm.wm.wire.send(wm.wm.manager, STOP, &[]);
    hears_all(&mut server);
    let heard = bar.heard(&mut server);
    assert_eq!(of(&heard, workspace, REMOVED).len(), 1);
    assert!(bar.made(&heard, WORKSPACE).is_empty());
    assert_eq!(bar.dones(&heard), 1);
    assert!(server.wm_workspaces().shown().is_empty());
}

#[test]
fn a_workspace_change_outside_a_render_round_drops_the_window_manager_with_nothing_shown() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let (mut bar, _) = Bar::binds(&mut server, true);
    let (mut wm, _) = Wm::binds(&mut server);
    let workspace = wm.wire.id();
    wm.wire
        .send(wm.manager, GET_WORKSPACE, &words(&[workspace]));
    let mut taken = Taken {
        wm,
        outputs: Vec::new(),
    };
    assert_eq!(
        taken.error(&mut server).map(|(code, _)| code),
        Some(SEQUENCE)
    );
    let heard = bar.heard(&mut server);
    assert!(bar.made(&heard, WORKSPACE).is_empty());
}

#[test]
fn a_setter_outside_a_render_round_drops_the_window_manager() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let mut wm = taken(&mut server);
    let space = wm.workspace();
    wm.wm.finish(&mut server, RENDER_FINISH);
    wm.says(space, SET_NAME, &text("late"));
    assert_eq!(wm.error(&mut server).map(|(code, _)| code), Some(SEQUENCE));
}

#[test]
fn more_workspaces_than_bach_keeps_drop_the_window_manager() {
    let mut server = server();
    let mut wm = taken(&mut server);
    for _ in 0..WORKSPACES {
        wm.workspace();
    }
    hears_all(&mut server);
    assert_eq!(server.wm_workspaces().shown().len(), 0);
    wm.workspace();
    assert_eq!(
        wm.error(&mut server).map(|(code, _)| code),
        Some(TOO_MANY_WORKSPACES)
    );
}

#[test]
fn as_many_workspaces_as_bach_keeps_are_shown() {
    let mut server = server();
    let mut wm = taken(&mut server);
    for _ in 0..WORKSPACES {
        wm.workspace();
    }
    wm.wm.finish(&mut server, RENDER_FINISH);
    assert_eq!(server.wm_workspaces().shown().len(), WORKSPACES);
}

#[test]
fn a_name_longer_than_bach_keeps_drops_the_window_manager_and_one_as_long_does_not() {
    let mut server = server();
    let mut wm = taken(&mut server);
    let space = wm.workspace();
    wm.says(space, SET_NAME, &text(&"n".repeat(NAME_BYTES)));
    wm.wm.finish(&mut server, RENDER_FINISH);
    assert_eq!(
        server
            .wm_workspaces()
            .shown()
            .values()
            .next()
            .map(|workspace| workspace.name.len()),
        Some(NAME_BYTES)
    );
    wm.rounds(&mut server);
    wm.says(space, SET_NAME, &text(&"n".repeat(NAME_BYTES + 1)));
    assert_eq!(
        wm.error(&mut server).map(|(code, _)| code),
        Some(INVALID_WORKSPACE)
    );
}

#[test]
fn a_state_that_does_not_exist_drops_the_window_manager() {
    let mut server = server();
    let mut wm = taken(&mut server);
    let space = wm.workspace();
    wm.says(space, SET_STATE, &words(&[8]));
    assert_eq!(
        wm.error(&mut server).map(|(code, _)| code),
        Some(INVALID_WORKSPACE)
    );
}

#[test]
fn a_bar_that_stops_is_finished_and_told_nothing_more() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let (mut bar, _) = Bar::binds(&mut server, true);
    bar.wire.send(bar.manager, BAR_STOP, &[]);
    let heard = bar.heard(&mut server);
    assert_eq!(bar.dones(&heard), 0);
    assert_eq!(
        heard
            .iter()
            .filter(|(from, code, _)| *from == bar.manager && *code == FINISHED)
            .count(),
        1
    );
    let mut wm = taken(&mut server);
    let first = wm.outputs[0];
    wm.named("unseen", 1, first, 0);
    wm.wm.finish(&mut server, RENDER_FINISH);
    assert!(bar.heard(&mut server).is_empty());
}

#[test]
fn another_monitor_in_a_lit_place_moves_the_group_to_its_output() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let (mut bar, heard) = Bar::binds(&mut server, true);
    let group = bar.made(&heard, GROUP)[0];
    let old = bar.outputs[0];
    let mut other = shown(1, 0);
    other.called = "GSM-LG-1".to_string();
    other.port = "HDMI-A-1".to_string();
    server.screens_and_outputs(Some(&[spot(1, 0)]), Some(&[other]));
    let heard = bar.heard(&mut server);
    assert_eq!(entered(&heard, group, OUTPUT_LEAVE), [old]);
    assert!(bar.made(&heard, GROUP).is_empty());
    assert_eq!(bar.dones(&heard), 1);
    bar.outputs.clear();
    let fresh = bar.wire.id();
    bar.wire.send(1, 1, &words(&[fresh]));
    let found = globals(&bar.wire.read(&mut server), fresh);
    bar.registry = fresh;
    bar.binds_outputs(&found);
    let heard = bar.heard(&mut server);
    assert_eq!(bar.outputs.len(), 1);
    assert_eq!(entered(&heard, group, OUTPUT_ENTER), bar.outputs);
}

#[test]
fn a_bar_that_destroyed_a_workspace_is_told_nothing_more_of_it_while_another_bar_is() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let (mut first, _) = Bar::binds(&mut server, true);
    let (mut second, _) = Bar::binds(&mut server, true);
    let mut wm = taken(&mut server);
    let screen = wm.outputs[0];
    let space = wm.named("both", 1, screen, 0);
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = first.heard(&mut server);
    let dropped = first.made(&heard, WORKSPACE)[0];
    let heard = second.heard(&mut server);
    let kept = second.made(&heard, WORKSPACE)[0];
    first.wire.send(dropped, DESTROY, &[]);
    wm.rounds(&mut server);
    wm.says(space, SET_STATE, &words(&[1]));
    wm.wm.finish(&mut server, RENDER_FINISH);
    assert!(first.heard(&mut server).is_empty());
    let heard = second.heard(&mut server);
    assert_eq!(of(&heard, kept, STATE), [words(&[1])]);
    assert_eq!(second.dones(&heard), 1);
    wm.rounds(&mut server);
    wm.says(space, DESTROY, &[]);
    wm.wm.finish(&mut server, RENDER_FINISH);
    assert!(first.heard(&mut server).is_empty());
    let heard = second.heard(&mut server);
    assert_eq!(of(&heard, kept, REMOVED).len(), 1);
}

const OFFER_NEW_WORKSPACES: u32 = 6;
const SET_ABILITIES: u32 = 5;
const ACTIVATE_REQUESTED: u32 = 0;
const DEACTIVATE_REQUESTED: u32 = 1;
const REMOVE_REQUESTED: u32 = 2;
const ASSIGN_REQUESTED: u32 = 3;
const WORKSPACE_REQUESTED: u32 = 7;
const COMMIT: u32 = 0;
const CREATE_WORKSPACE: u32 = 0;
const GROUP_CAPABILITIES: u32 = 0;
const ACTIVATE: u32 = 1;
const DEACTIVATE: u32 = 2;
const ASSIGN: u32 = 3;
const REMOVE: u32 = 4;

struct Asking {
    server: Server,
    bar: Bar,
    wm: Taken,
    groups: Vec<u32>,
    space: u32,
    workspace: u32,
}

fn asking(abilities: u32) -> Asking {
    let mut server = server();
    plugged(&mut server, &[1, 2]);
    let (mut bar, heard) = Bar::binds(&mut server, true);
    let groups = bar.made(&heard, GROUP);
    let mut wm = taken(&mut server);
    let first = wm.outputs[0];
    let space = wm.named("asked", 1, first, 0);
    wm.says(space, SET_ABILITIES, &words(&[abilities]));
    wm.wm
        .wire
        .send(wm.wm.manager, OFFER_NEW_WORKSPACES, &words(&[1]));
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    let workspace = bar.made(&heard, WORKSPACE)[0];
    Asking {
        server,
        bar,
        wm,
        groups,
        space,
        workspace,
    }
}

impl Asking {
    fn asks(&mut self, opcode: u32, args: &[u8]) {
        self.bar.wire.send(self.workspace, opcode, args);
    }

    fn commits(&mut self) -> Heard {
        self.bar.wire.send(self.bar.manager, COMMIT, &[]);
        hears_all(&mut self.server);
        self.wm.wm.heard(&mut self.server)
    }
}

#[test]
fn bars_are_told_what_each_workspace_offers_and_whether_new_ones_are_offered_with_the_round() {
    let mut server = server();
    plugged(&mut server, &[1]);
    let (mut bar, heard) = Bar::binds(&mut server, true);
    let groups = bar.made(&heard, GROUP);
    assert_eq!(of(&heard, groups[0], GROUP_CAPABILITIES), [words(&[0])]);
    let mut wm = taken(&mut server);
    let first = wm.outputs[0];
    let space = wm.named("able", 1, first, 0);
    wm.says(space, SET_ABILITIES, &words(&[1 | 8]));
    wm.wm
        .wire
        .send(wm.wm.manager, OFFER_NEW_WORKSPACES, &words(&[1]));
    hears_all(&mut server);
    assert!(bar.heard(&mut server).is_empty());
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    let workspace = bar.made(&heard, WORKSPACE)[0];
    assert_eq!(of(&heard, workspace, CAPABILITIES), [words(&[1 | 8])]);
    assert_eq!(of(&heard, groups[0], GROUP_CAPABILITIES), [words(&[1])]);
    assert_eq!(bar.dones(&heard), 1);
    wm.rounds(&mut server);
    wm.says(space, SET_ABILITIES, &words(&[2 | 4]));
    wm.wm
        .wire
        .send(wm.wm.manager, OFFER_NEW_WORKSPACES, &words(&[0]));
    wm.wm.finish(&mut server, RENDER_FINISH);
    let heard = bar.heard(&mut server);
    assert_eq!(of(&heard, workspace, CAPABILITIES), [words(&[2 | 4])]);
    assert_eq!(of(&heard, groups[0], GROUP_CAPABILITIES), [words(&[0])]);
    let (late, heard) = Bar::binds(&mut server, true);
    let group = late.made(&heard, GROUP)[0];
    assert_eq!(of(&heard, group, GROUP_CAPABILITIES), [words(&[0])]);
}

#[test]
fn a_bar_s_asks_reach_the_window_manager_after_its_commit_in_order_at_the_start_of_a_manage_round()
{
    let mut on = asking(1 | 2 | 4 | 8);
    on.asks(ACTIVATE, &[]);
    on.asks(DEACTIVATE, &[]);
    on.asks(REMOVE, &[]);
    let second = on.groups[1];
    on.asks(ASSIGN, &words(&[second]));
    on.bar
        .wire
        .send(on.groups[0], CREATE_WORKSPACE, &text("new"));
    hears_all(&mut on.server);
    assert!(on.wm.wm.heard(&mut on.server).is_empty());
    let heard = on.commits();
    let order: Vec<(u32, u32)> = heard.iter().map(|(from, code, _)| (*from, *code)).collect();
    let (first, other) = (on.wm.outputs[0], on.wm.outputs[1]);
    let start = order
        .iter()
        .position(|told| *told == (on.wm.wm.manager, super::managers::MANAGE_START))
        .unwrap();
    assert_eq!(
        order[..start]
            .iter()
            .filter(|(from, _)| *from == on.space || *from == first)
            .copied()
            .collect::<Vec<_>>(),
        [
            (on.space, ACTIVATE_REQUESTED),
            (on.space, DEACTIVATE_REQUESTED),
            (on.space, REMOVE_REQUESTED),
            (on.space, ASSIGN_REQUESTED),
            (first, WORKSPACE_REQUESTED),
        ]
    );
    assert_eq!(of(&heard, on.space, ASSIGN_REQUESTED), [words(&[other])]);
    assert_eq!(texts_of(&heard, first, WORKSPACE_REQUESTED), ["new"]);
    on.wm.wm.finish(&mut on.server, MANAGE_FINISH);
    on.wm.wm.finish(&mut on.server, RENDER_FINISH);
    on.wm.rounds(&mut on.server);
    let heard = on.wm.wm.finish(&mut on.server, RENDER_FINISH);
    assert!(of(&heard, on.space, ACTIVATE_REQUESTED).is_empty());
}

fn texts_of(heard: &Heard, object: u32, opcode: u32) -> Vec<String> {
    of(heard, object, opcode)
        .iter()
        .map(|body| text_of(body).unwrap_or_default())
        .collect()
}

#[test]
fn an_ask_the_workspace_does_not_offer_is_ignored_and_starts_no_round() {
    let mut on = asking(1);
    on.asks(REMOVE, &[]);
    on.asks(DEACTIVATE, &[]);
    let heard = on.commits();
    assert!(heard.is_empty());
    on.asks(ACTIVATE, &[]);
    let heard = on.commits();
    assert_eq!(of(&heard, on.space, ACTIVATE_REQUESTED).len(), 1);
}

#[test]
fn a_new_workspace_with_a_name_longer_than_bach_keeps_is_not_asked_for() {
    let mut on = asking(0);
    let first = on.groups[0];
    on.bar
        .wire
        .send(first, CREATE_WORKSPACE, &text(&"n".repeat(NAME_BYTES + 1)));
    hears_all(&mut on.server);
    assert_eq!(on.server.bars_pending(), [0]);
    assert!(on.commits().is_empty());
}

#[test]
fn asks_during_an_open_round_are_told_in_the_next() {
    let mut on = asking(1);
    on.wm.rounds(&mut on.server);
    on.asks(ACTIVATE, &[]);
    let heard = on.commits();
    assert!(of(&heard, on.space, ACTIVATE_REQUESTED).is_empty());
    let heard = on.wm.wm.finish(&mut on.server, RENDER_FINISH);
    assert_eq!(of(&heard, on.space, ACTIVATE_REQUESTED).len(), 1);
}

#[test]
fn abilities_or_an_offer_that_do_not_exist_drop_the_window_manager() {
    let mut server = server();
    let mut wm = taken(&mut server);
    let space = wm.workspace();
    wm.says(space, SET_ABILITIES, &words(&[16]));
    assert_eq!(
        wm.error(&mut server).map(|(code, _)| code),
        Some(INVALID_WORKSPACE)
    );
    let mut server = super::lifecycle::server();
    let mut wm = taken(&mut server);
    wm.wm
        .wire
        .send(wm.wm.manager, OFFER_NEW_WORKSPACES, &words(&[2]));
    assert_eq!(
        wm.error(&mut server).map(|(code, _)| code),
        Some(INVALID_WORKSPACE)
    );
}

#[test]
fn a_group_made_while_new_workspaces_are_offered_says_so() {
    let mut on = asking(0);
    plugged(&mut on.server, &[1, 2, 3]);
    let heard = on.bar.heard(&mut on.server);
    let made = on.bar.made(&heard, GROUP);
    assert_eq!(made.len(), 1);
    assert_eq!(of(&heard, made[0], GROUP_CAPABILITIES), [words(&[1])]);
}

#[test]
fn a_bar_holds_no_more_asks_than_bach_keeps_until_it_commits() {
    let mut on = asking(1);
    for _ in 0..WORKSPACE_ASKS + 8 {
        on.asks(ACTIVATE, &[]);
    }
    hears_all(&mut on.server);
    assert_eq!(on.server.bars_pending(), [WORKSPACE_ASKS]);
    let heard = on.commits();
    assert_eq!(
        of(&heard, on.space, ACTIVATE_REQUESTED).len(),
        WORKSPACE_ASKS
    );
    assert_eq!(on.server.bars_pending(), [0]);
}

fn held(server: &mut Server, place: u64) {
    let monitors = [Monitor {
        place: 1,
        own: "DEL-U2720Q-1".to_string(),
        given: None,
    }];
    server.monitors(&monitors, &[place]);
    server.screens_and_outputs(Some(&[spot(1, 0)]), Some(&[shown(1, 0)]));
    server.screens_settled();
}

#[test]
fn asks_naming_a_screen_that_goes_are_dropped_before_and_after_the_commit() {
    let mut on = asking(1 | 8);
    let second = on.groups[1];
    on.asks(ASSIGN, &words(&[second]));
    on.bar.wire.send(second, CREATE_WORKSPACE, &text("gone"));
    on.asks(ACTIVATE, &[]);
    hears_all(&mut on.server);
    assert_eq!(on.server.bars_pending(), [3]);
    plugged(&mut on.server, &[1]);
    assert_eq!(on.server.bars_pending(), [1]);
    on.bar.heard(&mut on.server);
    on.wm.wm.heard(&mut on.server);
    on.wm.wm.finish(&mut on.server, MANAGE_FINISH);
    on.wm.wm.finish(&mut on.server, RENDER_FINISH);
    let heard = on.commits();
    assert!(of(&heard, on.space, ASSIGN_REQUESTED).is_empty());
    assert!(texts_of(&heard, on.wm.outputs[1], WORKSPACE_REQUESTED).is_empty());
    assert_eq!(of(&heard, on.space, ACTIVATE_REQUESTED).len(), 1);
    on.wm.wm.finish(&mut on.server, MANAGE_FINISH);
    on.wm.wm.finish(&mut on.server, RENDER_FINISH);
    plugged(&mut on.server, &[1, 2]);
    let heard = on.bar.heard(&mut on.server);
    let back = on.bar.made(&heard, GROUP)[0];
    let heard = on.wm.wm.heard(&mut on.server);
    let output = on.wm.wm.made(&heard, super::managers::OUTPUT);
    on.wm.wm.finish(&mut on.server, MANAGE_FINISH);
    on.wm.wm.finish(&mut on.server, RENDER_FINISH);
    on.wm.rounds(&mut on.server);
    on.asks(ASSIGN, &words(&[back]));
    on.bar.wire.send(back, CREATE_WORKSPACE, &text("late"));
    on.bar.wire.send(on.bar.manager, COMMIT, &[]);
    hears_all(&mut on.server);
    held(&mut on.server, 2);
    let heard = on.wm.wm.finish(&mut on.server, RENDER_FINISH);
    assert_eq!(of(&heard, output[0], super::managers::REMOVED).len(), 0);
    assert!(of(&heard, on.space, ASSIGN_REQUESTED).is_empty());
    for output in output.iter().chain(&on.wm.outputs) {
        assert!(texts_of(&heard, *output, WORKSPACE_REQUESTED).is_empty());
    }
    assert_eq!(on.wm.wm.says(&heard, super::managers::MANAGE_START), 1);
}

#[test]
fn asks_a_bar_has_not_committed_do_not_reach_the_next_window_manager() {
    let mut on = asking(1);
    let first = on.groups[0];
    on.bar.wire.send(first, CREATE_WORKSPACE, &text("old"));
    on.asks(ACTIVATE, &[]);
    hears_all(&mut on.server);
    assert_eq!(on.server.bars_pending(), [2]);
    on.wm.wm.finish(&mut on.server, STOP);
    hears_all(&mut on.server);
    assert!(!on.server.wm.in_control());
    assert_eq!(on.server.bars_pending(), [0]);
    let mut next = taken(&mut on.server);
    next.wm
        .wire
        .send(next.wm.manager, OFFER_NEW_WORKSPACES, &words(&[1]));
    next.wm.finish(&mut on.server, RENDER_FINISH);
    on.bar.heard(&mut on.server);
    on.bar.wire.send(on.bar.manager, COMMIT, &[]);
    hears_all(&mut on.server);
    let heard = next.wm.heard(&mut on.server);
    for output in &next.outputs {
        assert!(texts_of(&heard, *output, WORKSPACE_REQUESTED).is_empty());
    }
    assert!(heard.is_empty());
}

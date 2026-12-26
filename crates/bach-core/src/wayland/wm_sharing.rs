use bach_model::WindowId;

use super::lifecycle::server;
use super::managers::{
    Heard, MANAGE_DIRTY, MANAGE_FINISH, RENDER_FINISH, SEQUENCE, WINDOW, Wm, of,
};
use super::toplevels::{App, Win, lit, name};
use super::wire::{error, hears_all, words};
use super::*;

const STOP: u32 = 0;
const GET_WORKSPACE: u32 = 5;
const WORKSPACE_DESTROY: u32 = 0;
const HIDE_FROM_CAPTURE: u32 = 13;
const SHOW_IN_CAPTURE: u32 = 14;
const SET_WORKSPACE: u32 = 15;
const HIDDEN_FROM_CAPTURE: u32 = 13;

fn two_windows(server: &mut Server) -> (App, Win, Win) {
    server.screens(&lit(1920, 1080));
    let mut app = App::new(server, &name("wm-sharing"));
    let first = app.shows(server, 640, 480);
    let second = app.shows(server, 320, 240);
    app.easel.desk.wire.read(server);
    (app, first, second)
}

fn ids(server: &Server) -> Vec<WindowId> {
    server
        .windows()
        .stack()
        .iter()
        .map(|window| window.id)
        .collect()
}

fn taken(server: &mut Server) -> (Wm, Vec<u32>) {
    let (mut wm, heard) = Wm::binds(server);
    let windows = wm.made(&heard, WINDOW);
    wm.finish(server, MANAGE_FINISH);
    (wm, windows)
}

fn hidden_told(heard: &Heard, windows: &[u32]) -> Vec<u32> {
    windows
        .iter()
        .copied()
        .filter(|window| !of(heard, *window, HIDDEN_FROM_CAPTURE).is_empty())
        .collect()
}

fn next_render(wm: &mut Wm, server: &mut Server) {
    wm.finish(server, MANAGE_DIRTY);
    wm.finish(server, MANAGE_FINISH);
}

fn ended(wm: &mut Wm, server: &mut Server) -> Option<(u32, String)> {
    hears_all(server);
    let _ = server.flush();
    error(&wm.wire.ended().0)
}

#[test]
fn a_window_is_hidden_from_capture_once_its_render_round_is_shown() {
    let mut server = server();
    let (_app, _first, _second) = two_windows(&mut server);
    let id = ids(&server)[0];
    let (mut wm, windows) = taken(&mut server);
    wm.wire.send(windows[0], HIDE_FROM_CAPTURE, &[]);
    hears_all(&mut server);
    assert!(!server.windows().unseen(id));
    wm.finish(&mut server, RENDER_FINISH);
    assert!(server.windows().unseen(id));
    assert!(!server.windows().unseen(ids(&server)[1]));
    next_render(&mut wm, &mut server);
    wm.wire.send(windows[0], SHOW_IN_CAPTURE, &[]);
    wm.finish(&mut server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert!(!server.windows().unseen(id));
    assert_eq!(server.windows().broken(), None);
}

#[test]
fn hiding_from_capture_in_a_manage_round_lets_the_window_manager_go() {
    let mut server = server();
    let (_app, _first, _second) = two_windows(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(windows[0], HIDE_FROM_CAPTURE, &[]);
    let said = ended(&mut wm, &mut server);
    assert_eq!(said.map(|(code, _)| code), Some(SEQUENCE));
    assert!(!server.wm.in_control());
    assert!(ids(&server).iter().all(|id| !server.windows().unseen(*id)));
}

#[test]
fn a_window_hidden_from_capture_stays_hidden_after_its_window_manager_goes_and_the_next_is_told() {
    let mut server = server();
    let (_app, _first, _second) = two_windows(&mut server);
    let id = ids(&server)[1];
    let (mut wm, windows) = taken(&mut server);
    wm.wire.send(windows[1], HIDE_FROM_CAPTURE, &[]);
    wm.finish(&mut server, RENDER_FINISH);
    wm.finish(&mut server, STOP);
    hears_all(&mut server);
    assert!(!server.wm.in_control());
    assert!(server.windows().unseen(id));
    assert_eq!(server.windows().broken(), None);
    server.rebuilds();
    assert!(server.windows().unseen(id));
    assert!(!server.windows().unseen(ids(&server)[0]));
    let (mut next, heard) = Wm::binds(&mut server);
    let windows = next.made(&heard, WINDOW);
    assert_eq!(hidden_told(&heard, &windows), [windows[1]]);
    next.finish(&mut server, MANAGE_FINISH);
    next.finish(&mut server, RENDER_FINISH);
    assert!(server.windows().unseen(id));
    next_render(&mut next, &mut server);
    next.wire.send(windows[1], SHOW_IN_CAPTURE, &[]);
    next.finish(&mut server, RENDER_FINISH);
    assert!(!server.windows().unseen(id));
    next.finish(&mut server, STOP);
    hears_all(&mut server);
    let (last, heard) = Wm::binds(&mut server);
    let windows = last.made(&heard, WINDOW);
    assert!(hidden_told(&heard, &windows).is_empty());
}

#[test]
fn a_window_joins_the_workspace_it_is_put_on_once_the_round_is_shown() {
    let mut server = server();
    let (_app, _first, _second) = two_windows(&mut server);
    let window = ids(&server);
    let (mut wm, windows) = taken(&mut server);
    let workspace = wm.wire.id();
    wm.wire
        .send(wm.manager, GET_WORKSPACE, &words(&[workspace]));
    wm.wire
        .send(windows[0], SET_WORKSPACE, &words(&[workspace]));
    wm.wire
        .send(windows[1], SET_WORKSPACE, &words(&[workspace]));
    hears_all(&mut server);
    assert_eq!(server.wm_workspaces().on(window[0]), None);
    wm.finish(&mut server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    let on = server.wm_workspaces().on(window[0]);
    assert!(on.is_some());
    assert_eq!(server.wm_workspaces().windows_on(on.unwrap()), window);
    next_render(&mut wm, &mut server);
    wm.wire.send(windows[1], SET_WORKSPACE, &words(&[0]));
    wm.finish(&mut server, RENDER_FINISH);
    assert_eq!(server.wm_workspaces().windows_on(on.unwrap()), [window[0]]);
    assert_eq!(server.wm_workspaces().on(window[1]), None);
}

#[test]
fn putting_a_window_on_a_workspace_in_a_manage_round_lets_the_window_manager_go() {
    let mut server = server();
    let (_app, _first, _second) = two_windows(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(windows[0], SET_WORKSPACE, &words(&[0]));
    let said = ended(&mut wm, &mut server);
    assert_eq!(said.map(|(code, _)| code), Some(SEQUENCE));
    assert!(!server.wm.in_control());
}

#[test]
fn a_window_whose_workspace_goes_or_that_closes_is_on_none() {
    let mut server = server();
    let (mut app, _first, second) = two_windows(&mut server);
    let window = ids(&server);
    let (mut wm, windows) = taken(&mut server);
    let workspace = wm.wire.id();
    wm.wire
        .send(wm.manager, GET_WORKSPACE, &words(&[workspace]));
    wm.wire
        .send(windows[0], SET_WORKSPACE, &words(&[workspace]));
    wm.wire
        .send(windows[1], SET_WORKSPACE, &words(&[workspace]));
    wm.finish(&mut server, RENDER_FINISH);
    let on = server.wm_workspaces().on(window[0]).unwrap();
    app.easel.destroy(second.top);
    app.easel.desk.wire.read(&mut server);
    assert_eq!(server.wm_workspaces().windows_on(on), [window[0]]);
    wm.heard(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    let kept = wm.wire.id();
    wm.wire.send(wm.manager, GET_WORKSPACE, &words(&[kept]));
    wm.wire.send(windows[1], SET_WORKSPACE, &words(&[kept]));
    wm.wire.send(workspace, WORKSPACE_DESTROY, &[]);
    wm.finish(&mut server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert_eq!(server.wm_workspaces().on(window[0]), None);
    assert_eq!(server.wm_workspaces().on(window[1]), None);
    assert_eq!(server.wm_workspaces().shown().len(), 1);
    assert!(server.wm.in_control());
}

#[test]
fn when_the_window_manager_goes_no_window_is_on_a_workspace() {
    let mut server = server();
    let (_app, _first, _second) = two_windows(&mut server);
    let window = ids(&server);
    let (mut wm, windows) = taken(&mut server);
    let workspace = wm.wire.id();
    wm.wire
        .send(wm.manager, GET_WORKSPACE, &words(&[workspace]));
    wm.wire
        .send(windows[0], SET_WORKSPACE, &words(&[workspace]));
    wm.finish(&mut server, RENDER_FINISH);
    assert!(server.wm_workspaces().on(window[0]).is_some());
    wm.finish(&mut server, STOP);
    hears_all(&mut server);
    assert_eq!(server.wm_workspaces().on(window[0]), None);
}

#[test]
fn a_window_that_closes_during_the_render_round_joins_no_workspace() {
    let mut server = server();
    let (mut app, _first, second) = two_windows(&mut server);
    let window = ids(&server);
    let (mut wm, windows) = taken(&mut server);
    let workspace = wm.wire.id();
    wm.wire
        .send(wm.manager, GET_WORKSPACE, &words(&[workspace]));
    app.easel.destroy(second.top);
    app.easel.desk.wire.read(&mut server);
    wm.wire
        .send(windows[0], SET_WORKSPACE, &words(&[workspace]));
    wm.wire
        .send(windows[1], SET_WORKSPACE, &words(&[workspace]));
    wm.finish(&mut server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    let on = server.wm_workspaces().on(window[0]).unwrap();
    assert_eq!(server.wm_workspaces().windows_on(on), [window[0]]);
    assert_eq!(server.wm_workspaces().on(window[1]), None);
}

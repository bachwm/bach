use super::lifecycle::server;
use super::managers::{Heard, MANAGE_FINISH, MANAGE_START, WINDOW, Wm, of};
use super::toplevels::{App, Win, lit, name};
use super::wire::{error, hears_all, word, words};
use super::*;

const STOP: u32 = 0;
const DESTROY: u32 = 1;
const WRITE_NOTE: u32 = 7;
const KEEP_NOTE: u32 = 8;
const NOTE: u32 = 7;
const NOTE_END: u32 = 8;
const LABEL_ROOM: u32 = 9;
const IDENTIFIER: u32 = 14;
const NOTE_TOO_LONG: u32 = 11;

fn one_window(server: &mut Server) -> (App, Win) {
    server.screens(&lit(200, 100));
    let mut app = App::new(server, &name("wm-notes"));
    let win = app.shows(server, 40, 20);
    app.easel.desk.wire.read(server);
    (app, win)
}

fn array(bytes: &[u8]) -> Vec<u8> {
    let mut body = words(&[u32::try_from(bytes.len()).unwrap()]);
    body.extend_from_slice(bytes);
    while !body.len().is_multiple_of(4) {
        body.push(0);
    }
    body
}

fn write(wm: &mut Wm, server: &mut Server, part: &[u8]) {
    wm.wire.send(wm.manager, WRITE_NOTE, &array(part));
    hears_all(server);
}

fn keep(wm: &mut Wm, server: &mut Server) {
    wm.wire.send(wm.manager, KEEP_NOTE, &[]);
    hears_all(server);
}

fn parts(wm: &Wm, heard: &Heard) -> Vec<Vec<u8>> {
    of(heard, wm.manager, NOTE)
        .iter()
        .map(|body| body[4..4 + word(body, 0) as usize].to_vec())
        .collect()
}

fn told_at(wm: &Wm, heard: &Heard, opcode: u32) -> Vec<usize> {
    heard
        .iter()
        .enumerate()
        .filter(|(_, (from, code, _))| *from == wm.manager && *code == opcode)
        .map(|(at, _)| at)
        .collect()
}

fn next_manager(first: Wm, server: &mut Server) -> (Wm, Heard) {
    let mut first = first;
    first.finish(server, STOP);
    first.wire.send(first.manager, DESTROY, &[]);
    first.heard(server);
    Wm::binds(server)
}

fn identifiers(heard: &Heard, windows: &[u32]) -> Vec<u64> {
    windows
        .iter()
        .map(|window| {
            let told = of(heard, *window, IDENTIFIER);
            assert_eq!(told.len(), 1);
            (u64::from(word(&told[0], 0)) << 32) | u64::from(word(&told[0], 4))
        })
        .collect()
}

#[test]
fn a_kept_note_is_told_to_the_next_window_manager_before_its_first_round() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut first, heard) = Wm::binds(&mut server);
    assert!(parts(&first, &heard).is_empty());
    assert_eq!(first.says(&heard, NOTE_END), 1);
    assert!(told_at(&first, &heard, NOTE_END)[0] < told_at(&first, &heard, MANAGE_START)[0]);
    first.finish(&mut server, MANAGE_FINISH);
    write(&mut first, &mut server, b"workspace 3 ");
    write(&mut first, &mut server, b"holds window 7");
    keep(&mut first, &mut server);
    assert!(error(&first.wire.take()).is_none());
    let (second, heard) = next_manager(first, &mut server);
    assert_eq!(
        parts(&second, &heard).concat(),
        b"workspace 3 holds window 7"
    );
    let ends = told_at(&second, &heard, NOTE_END);
    assert_eq!(ends.len(), 1);
    assert!(
        told_at(&second, &heard, NOTE)
            .iter()
            .all(|at| *at < ends[0])
    );
    assert!(ends[0] < told_at(&second, &heard, MANAGE_START)[0]);
}

#[test]
fn a_window_manager_of_version_2_is_told_how_many_labels_fit_before_its_first_round() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    server.held = held::Held::new(held::Limits::with_room_for(1024));
    let (first, heard) = Wm::binds(&mut server);
    assert_eq!(first.says(&heard, NOTE_END), 1);
    assert_eq!(first.says(&heard, LABEL_ROOM), 0);
    drop(first);
    hears_all(&mut server);
    let (mut second, heard) = Wm::binds_as(&mut server, 2);
    assert_eq!(of(&heard, second.manager, LABEL_ROOM), [words(&[12])]);
    let told = told_at(&second, &heard, LABEL_ROOM)[0];
    assert!(told_at(&second, &heard, NOTE_END)[0] < told);
    assert!(told < told_at(&second, &heard, MANAGE_START)[0]);
    second.finish(&mut server, MANAGE_FINISH);
    assert!(error(&second.wire.take()).is_none());
}

#[test]
fn a_long_note_is_told_in_parts_that_each_fit_a_message() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut first, _) = Wm::binds(&mut server);
    first.finish(&mut server, MANAGE_FINISH);
    let written: Vec<u8> = (0..10_000u32).map(|n| (n % 251) as u8).collect();
    for part in written.chunks(3000) {
        write(&mut first, &mut server, part);
    }
    keep(&mut first, &mut server);
    let (second, heard) = next_manager(first, &mut server);
    let told = parts(&second, &heard);
    assert!(told.len() >= 3);
    assert!(told.iter().all(|part| part.len() <= 4000));
    assert_eq!(told.concat(), written);
}

#[test]
fn a_note_of_64_kib_written_in_parts_of_4000_bytes_comes_back_whole() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut first, _) = Wm::binds(&mut server);
    first.finish(&mut server, MANAGE_FINISH);
    let written: Vec<u8> = (0..64 * 1024u32).map(|n| (n % 241) as u8).collect();
    for part in written.chunks(4000) {
        write(&mut first, &mut server, part);
    }
    keep(&mut first, &mut server);
    assert!(error(&first.wire.take()).is_none());
    let (second, heard) = next_manager(first, &mut server);
    assert_eq!(parts(&second, &heard).concat(), written);
}

#[test]
fn a_draft_that_is_not_kept_is_thrown_away_when_the_window_manager_goes() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut first, _) = Wm::binds(&mut server);
    first.finish(&mut server, MANAGE_FINISH);
    write(&mut first, &mut server, b"kept");
    keep(&mut first, &mut server);
    write(&mut first, &mut server, b"half");
    drop(first);
    server.dispatch().unwrap();
    assert!(!server.wm.in_control());
    let (mut second, heard) = Wm::binds(&mut server);
    assert_eq!(parts(&second, &heard).concat(), b"kept");
    second.finish(&mut server, MANAGE_FINISH);
    keep(&mut second, &mut server);
    let (third, heard) = next_manager(second, &mut server);
    assert!(parts(&third, &heard).is_empty());
    assert_eq!(third.says(&heard, NOTE_END), 1);
}

#[test]
fn a_note_longer_than_64_kib_lets_the_window_manager_go_and_the_kept_one_stays() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut first, _) = Wm::binds(&mut server);
    first.finish(&mut server, MANAGE_FINISH);
    write(&mut first, &mut server, b"kept");
    keep(&mut first, &mut server);
    let part = vec![7u8; 4000];
    for _ in 0..17 {
        first.wire.send(first.manager, WRITE_NOTE, &array(&part));
    }
    hears_all(&mut server);
    let _ = server.flush();
    assert_eq!(
        error(&first.wire.ended().0).map(|(code, _)| code),
        Some(NOTE_TOO_LONG)
    );
    assert!(!server.wm.in_control());
    let (second, heard) = Wm::binds(&mut server);
    assert_eq!(parts(&second, &heard).concat(), b"kept");
}

#[test]
fn each_window_is_told_its_number_which_stays_for_the_next_window_manager() {
    let mut server = server();
    let (mut app, _win) = one_window(&mut server);
    let _second = app.shows(&mut server, 30, 20);
    app.easel.desk.wire.read(&mut server);
    let (first, heard) = Wm::binds(&mut server);
    let windows = first.made(&heard, WINDOW);
    assert_eq!(windows.len(), 2);
    let numbers = identifiers(&heard, &windows);
    assert_ne!(numbers[0], numbers[1]);
    let mut known: Vec<u64> = server
        .windows()
        .stack()
        .iter()
        .map(|top| top.id.0)
        .collect();
    known.sort_unstable();
    let mut told = numbers.clone();
    told.sort_unstable();
    assert_eq!(told, known);
    let (second, heard) = next_manager(first, &mut server);
    let windows = second.made(&heard, WINDOW);
    let mut again = identifiers(&heard, &windows);
    again.sort_unstable();
    assert_eq!(again, told);
}

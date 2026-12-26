use super::lifecycle::{Dice, SEEDS, server};
use super::pictures::ends_clean;
use super::shell::ASKS;
use super::toplevels::{App, Win, events, lit, name};
use super::wire::{error, hears_all, word, words};
use super::*;

const CLIENT_SIDE: u32 = 1;
const SERVER_SIDE: u32 = 2;
const KDE_NONE: u32 = 0;
const KDE_CLIENT: u32 = 1;
const KDE_SERVER: u32 = 2;
const DESTROY: u32 = 0;
const SET_MODE: u32 = 1;
const UNSET_MODE: u32 = 2;
const ALREADY_THERE: u32 = 1;
const ORPHANED: u32 = 2;
const NO_SUCH_MODE: u32 = 3;

#[derive(Debug, Default, PartialEq, Eq)]
struct Answer {
    modes: Vec<u32>,
    serials: Vec<u32>,
    mode_first: bool,
}

fn door(app: &mut App, server: &mut Server) -> u32 {
    app.easel.desk.door(server, "zxdg_decoration_manager_v1", 2)
}

fn decorated(app: &mut App, door: u32, win: Win) -> u32 {
    let choice = app.easel.desk.wire.id();
    app.easel
        .desk
        .wire
        .send(door, 1, &words(&[choice, win.top]));
    choice
}

fn answer(app: &mut App, server: &mut Server, choice: u32, win: Win) -> Answer {
    let mut answer = Answer::default();
    for (from, opcode, body) in events(&app.easel.desk.wire.read(server)) {
        if from == choice && opcode == 0 {
            answer.mode_first |= answer.serials.is_empty();
            answer.modes.push(word(&body, 0));
        } else if from == win.xdg && opcode == 0 {
            answer.serials.push(word(&body, 0));
        }
    }
    answer
}

#[test]
fn a_new_window_is_told_before_its_first_picture_that_it_draws_no_title_bar() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("bare"));
    let door = door(&mut app, &mut server);
    let win = app.window();
    let choice = decorated(&mut app, door, win);
    app.easel
        .desk
        .wire
        .send(choice, SET_MODE, &words(&[CLIENT_SIDE]));
    assert_eq!(
        answer(&mut app, &mut server, choice, win),
        Answer::default()
    );
    app.easel.commit(win.surface);
    let heard = answer(&mut app, &mut server, choice, win);
    assert_eq!(heard.modes, [SERVER_SIDE]);
    assert_eq!(heard.serials.len(), 1);
    assert!(heard.mode_first);
    ends_clean(app.easel, server);
}

#[test]
fn a_window_that_asks_later_or_for_its_own_title_bar_gets_the_same_answer() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("bare-later"));
    let door = door(&mut app, &mut server);
    let win = app.shows(&mut server, 90, 70);
    app.takes_the_keys(&mut server, win);
    let choice = decorated(&mut app, door, win);
    let heard = answer(&mut app, &mut server, choice, win);
    assert_eq!((heard.modes, heard.serials.len()), (vec![SERVER_SIDE], 1));
    app.acks(win, heard.serials[0]);
    for (ask, body) in [
        (SET_MODE, vec![CLIENT_SIDE]),
        (SET_MODE, vec![SERVER_SIDE]),
        (UNSET_MODE, vec![]),
    ] {
        app.easel.desk.wire.send(choice, ask, &words(&body));
        let heard = answer(&mut app, &mut server, choice, win);
        assert!(heard.modes.iter().all(|mode| *mode == SERVER_SIDE));
        assert_eq!(heard.serials.len(), 1);
        app.acks(win, heard.serials[0]);
    }
    ends_clean(app.easel, server);
}

#[test]
fn a_choice_made_anew_is_told_its_answer_with_and_without_a_commit_between() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("bare-anew"));
    let door = door(&mut app, &mut server);
    let win = app.shows(&mut server, 90, 70);
    app.takes_the_keys(&mut server, win);
    let mut choice = decorated(&mut app, door, win);
    let heard = answer(&mut app, &mut server, choice, win);
    app.acks(win, heard.serials[0]);
    for commit in [false, true, false] {
        app.easel.desk.wire.send(choice, DESTROY, &[]);
        if commit {
            app.easel.commit(win.surface);
        }
        choice = decorated(&mut app, door, win);
        let heard = answer(&mut app, &mut server, choice, win);
        assert_eq!(heard.modes, [SERVER_SIDE], "a commit between: {commit}");
        assert_eq!(heard.serials.len(), 1);
        app.acks(win, heard.serials[0]);
    }
    ends_clean(app.easel, server);
}

#[test]
fn an_app_that_keeps_choosing_gets_a_few_answers_until_it_takes_them() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("bare-flood"));
    let door = door(&mut app, &mut server);
    let win = app.shows(&mut server, 90, 70);
    app.takes_the_keys(&mut server, win);
    let choice = decorated(&mut app, door, win);
    for round in 0..200 {
        app.easel
            .desk
            .wire
            .send(choice, SET_MODE, &words(&[1 + round % 2]));
        if round % 32 == 31 {
            hears_all(&mut server);
        }
    }
    let heard = answer(&mut app, &mut server, choice, win);
    assert_eq!(heard.serials.len(), ASKS);
    app.acks(win, heard.serials[ASKS - 1]);
    let late = answer(&mut app, &mut server, choice, win);
    assert_eq!(late.serials.len(), 1);
    app.acks(win, late.serials[0]);
    assert_eq!(
        answer(&mut app, &mut server, choice, win),
        Answer::default()
    );
    ends_clean(app.easel, server);
}

#[test]
fn an_app_that_uses_the_choice_wrongly_is_let_go_and_bach_goes_on() {
    for (code, why) in [
        (ALREADY_THERE, "two for one window"),
        (ORPHANED, "the window goes first"),
        (NO_SUCH_MODE, "a mode nobody knows"),
    ] {
        let mut server = server();
        let mut app = App::new(&mut server, &name("bare-wrong"));
        let door = door(&mut app, &mut server);
        let win = app.shows(&mut server, 90, 70);
        let choice = decorated(&mut app, door, win);
        match code {
            ALREADY_THERE => {
                decorated(&mut app, door, win);
            }
            ORPHANED => app.easel.desk.wire.send(win.top, 0, &[]),
            _ => app.easel.desk.wire.send(choice, SET_MODE, &words(&[7])),
        }
        hears_all(&mut server);
        server.flush().unwrap();
        let (said, closed) = app.easel.desk.wire.ended();
        assert_eq!(error(&said).map(|(code, _)| code), Some(code), "{why}");
        assert!(closed, "{why}");
        let mut other = App::new(&mut server, &name("bare-wrong-other"));
        other.shows(&mut server, 10, 10);
        hears_all(&mut server);
        assert_eq!(server.shell.tops.len(), 1, "{why}");
    }
}

fn kde(app: &mut App, server: &mut Server) -> u32 {
    app.easel
        .desk
        .door(server, "org_kde_kwin_server_decoration_manager", 1)
}

fn kde_choice(app: &mut App, door: u32, win: Win) -> u32 {
    let choice = app.easel.desk.wire.id();
    app.easel
        .desk
        .wire
        .send(door, 0, &words(&[choice, win.surface]));
    choice
}

fn kde_modes(app: &mut App, server: &mut Server, object: u32) -> Vec<u32> {
    events(&app.easel.desk.wire.read(server))
        .iter()
        .filter(|(from, opcode, _)| *from == object && *opcode == 0)
        .map(|(_, _, body)| word(body, 0))
        .collect()
}

#[test]
fn a_gtk_app_is_offered_no_title_bar_and_keeps_its_own_when_it_wants_one() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("bare-gtk"));
    let door = kde(&mut app, &mut server);
    assert_eq!(kde_modes(&mut app, &mut server, door), [KDE_SERVER]);
    let win = app.window();
    let choice = kde_choice(&mut app, door, win);
    assert_eq!(kde_modes(&mut app, &mut server, choice), [KDE_SERVER]);
    for mode in [KDE_CLIENT, KDE_SERVER, KDE_NONE] {
        app.easel.desk.wire.send(choice, 1, &words(&[mode]));
        assert_eq!(kde_modes(&mut app, &mut server, choice), [mode]);
    }
    app.easel.desk.wire.send(choice, 1, &words(&[9]));
    assert!(kde_modes(&mut app, &mut server, choice).is_empty());
    app.easel.desk.wire.send(choice, 0, &[]);
    ends_clean(app.easel, server);
}

#[test]
fn a_gtk_app_that_insists_on_its_own_title_bar_is_settled_after_one_answer() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("bare-insists"));
    let door = kde(&mut app, &mut server);
    let win = app.window();
    let choice = kde_choice(&mut app, door, win);
    let mut asked = 0;
    loop {
        let heard = kde_modes(&mut app, &mut server, choice);
        if heard.iter().all(|mode| *mode == KDE_CLIENT) {
            break;
        }
        asked += 1;
        assert!(asked < 5, "the app and Bach keep contradicting each other");
        app.easel.desk.wire.send(choice, 1, &words(&[KDE_CLIENT]));
    }
    assert_eq!(asked, 1);
    ends_clean(app.easel, server);
}

#[test]
fn a_dropped_choice_makes_room_for_another_while_the_app_stays() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("bare-room"));
    let viewporter = app.easel.desk.door(&mut server, "wp_viewporter", 1);
    let xdg = door(&mut app, &mut server);
    let older = kde(&mut app, &mut server);
    let win = app.window();
    let view = app.easel.desk.wire.id();
    app.easel
        .desk
        .wire
        .send(viewporter, 1, &words(&[view, win.surface]));
    let views = |server: &mut Server| {
        hears_all(server);
        let mut all = Vec::new();
        server
            .handle
            .backend_handle()
            .with_all_clients(|client| all.push(client));
        assert_eq!(all.len(), 1);
        server.held.of(&all[0]).views
    };
    assert_eq!(views(&mut server), 1);
    for _ in 0..3 {
        let one = decorated(&mut app, xdg, win);
        assert_eq!(views(&mut server), 2);
        let other = kde_choice(&mut app, older, win);
        assert_eq!(views(&mut server), 3);
        app.easel.desk.wire.send(one, DESTROY, &[]);
        assert_eq!(views(&mut server), 2);
        app.easel.desk.wire.send(other, 0, &[]);
        assert_eq!(views(&mut server), 1);
    }
    ends_clean(app.easel, server);
}

#[test]
fn an_app_of_the_first_version_that_asks_late_is_answered_and_not_let_go() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("bare-first"));
    let door = app
        .easel
        .desk
        .door(&mut server, "zxdg_decoration_manager_v1", 1);
    let win = app.shows(&mut server, 90, 70);
    app.takes_the_keys(&mut server, win);
    let choice = decorated(&mut app, door, win);
    let heard = answer(&mut app, &mut server, choice, win);
    assert_eq!((heard.modes, heard.serials.len()), (vec![SERVER_SIDE], 1));
    assert_eq!(server.clients(), 1);
    ends_clean(app.easel, server);
}

#[test]
fn choices_made_and_dropped_in_any_order_leave_nothing_behind() {
    for seed in SEEDS {
        let mut dice = Dice(seed);
        let mut server = server();
        server.screens(&lit(1000, 800));
        let mut app = App::new(&mut server, &name("bare-any"));
        let door = door(&mut app, &mut server);
        let wins = [(); 3].map(|()| app.window());
        let mut choices = [None; 3];
        for _ in 0..120 {
            let at = dice.below(3) as usize;
            let win = wins[at];
            match (dice.below(5), choices[at]) {
                (0, None) => choices[at] = Some(decorated(&mut app, door, win)),
                (1, Some(choice)) => {
                    app.easel.desk.wire.send(choice, DESTROY, &[]);
                    choices[at] = None;
                }
                (2, Some(choice)) => {
                    let mode = 1 + dice.below(2);
                    app.easel.desk.wire.send(choice, SET_MODE, &words(&[mode]));
                }
                (3, _) => app.easel.commit(win.surface),
                _ => {
                    let asked = app.easel.desk.wire.id();
                    app.easel.desk.wire.send(1, 0, &words(&[asked]));
                    let heard = app.hears_each(&mut server, &wins);
                    for (win, heard) in wins.iter().zip(heard) {
                        if let Some(last) = heard.serials.last() {
                            app.acks(*win, *last);
                        }
                    }
                }
            }
        }
        hears_all(&mut server);
        assert_eq!(server.shell.tops.len(), 3);
        for (win, choice) in wins.iter().zip(choices) {
            if let Some(choice) = choice {
                app.easel.desk.wire.send(choice, DESTROY, &[]);
            }
            app.easel.desk.wire.send(win.top, 0, &[]);
        }
        ends_clean(app.easel, server);
    }
}

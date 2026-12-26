use bach_model::Part;

use super::hands::{BUTTON, ENTER, FOCUSED, Hand, Heard, LEFT, MOUSE};
use super::menus::{drawn, grabbed, surface_of};
use super::paneled::{
    BAR, Face, LAUNCHER, Shelf, both, clicked, on_screen, one, placed, show, states, two, typed,
};
use super::pictures::ends_clean;
use super::shell::ASKS;
use super::toplevels::{Menu, Told, Win, events, told};
use super::wire::{error, times_heard_from, word};
use super::*;

pub(super) const GET_POPUP: u32 = 5;
const GET_XDG_SURFACE: u32 = 2;
const POPUP: u32 = 2;
const ALREADY_CONSTRUCTED: u32 = 2;
const GRAB: u32 = 1;
const GONE: u32 = 7;
pub(super) const REPOSITION: u32 = 2;

fn asked(shelf: &mut Shelf, bar: Face, anchor: (i32, i32)) -> Menu {
    let positioner = shelf.hand.app.positioner((100, 100), anchor, true);
    let menu = shelf.hand.app.unsaid_menu(0, positioner);
    shelf.send(bar.role, GET_POPUP, &[menu.popup]);
    menu
}

pub(super) fn tooltip(
    shelf: &mut Shelf,
    server: &mut Server,
    bar: Face,
    anchor: (i32, i32),
) -> Menu {
    let menu = asked(shelf, bar, anchor);
    shelf.hand.app.easel.commit(menu.surface);
    let heard = shelf.hand.heard(server);
    assert!(!told(&heard, &menu).done);
    drawn(&mut shelf.hand, &heard, &menu);
    shelf.hand.heard(server);
    menu
}

fn pressed(shelf: &mut Shelf, server: &mut Server) -> u32 {
    server.button(MOUSE, LEFT, true);
    let heard = shelf.hand.heard(server);
    let serial = word(shelf.hand.pointer_heard(&heard, BUTTON).last().unwrap(), 0);
    server.button(MOUSE, LEFT, false);
    shelf.hand.heard(server);
    serial
}

fn held(shelf: &mut Shelf, server: &mut Server, bar: Face, x: i32) -> (Menu, Heard) {
    server.pointer_to(f64::from(x), 10.0);
    shelf.hand.heard(server);
    let serial = pressed(shelf, server);
    let menu = asked(shelf, bar, (x, 20));
    grabbed(&mut shelf.hand, &menu, serial);
    let mut heard = shelf.hand.heard(server);
    assert!(!told(&heard, &menu).done);
    drawn(&mut shelf.hand, &heard, &menu);
    heard.extend(shelf.hand.heard(server));
    (menu, heard)
}

fn keys_on(hand: &Hand, heard: &Heard) -> Vec<u32> {
    let entered = hand.keyboard_heard(heard, FOCUSED);
    entered.iter().map(|body| surface_of(body)).collect()
}

fn bar_over_a_window(what: &str) -> (Server, Hand, Win, Shelf, Face) {
    let mut server = both();
    let mut app = Hand::new(&mut server, &format!("{what}-app"));
    let win = app.shows(&mut server, 1280, 690);
    let mut shelf = Shelf::new(&mut server, what);
    let (bar, _) = shelf.shows(&mut server, BAR);
    app.heard(&mut server);
    (server, app, win, shelf, bar)
}

#[test]
fn a_tooltip_of_a_bar_stands_by_the_bar_over_the_window_and_leaves_it_the_keys() {
    let (mut server, mut app, win, mut shelf, bar) = bar_over_a_window("popped-tip");
    let positioner = shelf.hand.app.positioner((100, 100), (1270, 20), true);
    let tip = shelf.hand.app.unsaid_menu(0, positioner);
    let heard = shelf.hand.heard(&mut server);
    assert!(!told(&heard, &tip).done);
    assert_eq!(server.windows().popups().len(), 0);
    shelf.send(bar.role, GET_POPUP, &[tip.popup]);
    shelf.hand.app.easel.commit(tip.surface);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(told(&heard, &tip).places, [(1180, 30, 100, 100)]);
    drawn(&mut shelf.hand, &heard, &tip);
    let heard = shelf.hand.heard(&mut server);
    assert!(keys_on(&shelf.hand, &heard).is_empty());
    assert_eq!(
        on_screen(&server, one()),
        [win.surface, bar.surface, tip.surface]
    );
    assert_eq!(placed(&server, one())[2].1, (1180, 30));
    assert_eq!(on_screen(&server, two()), [win.surface]);
    assert_eq!(typed(&mut app, &mut server), 2);
    server.pointer_to(1200.0, 50.0);
    app.heard(&mut server);
    let heard = shelf.hand.heard(&mut server);
    let entered = shelf.hand.pointer_heard(&heard, ENTER);
    assert_eq!(surface_of(entered.last().unwrap()), tip.surface);
    assert_eq!(clicked(&mut shelf.hand, &mut server), 2);
    assert_eq!(typed(&mut app, &mut server), 2);
    drop(app);
    ends_clean(shelf.hand.app.easel, server);
}

#[test]
fn a_menu_of_a_bar_holds_the_keys_and_a_click_elsewhere_closes_it_and_does_nothing_else() {
    let (mut server, mut app, win, mut shelf, bar) = bar_over_a_window("popped-menu");
    let (menu, heard) = held(&mut shelf, &mut server, bar, 600);
    assert_eq!(keys_on(&shelf.hand, &heard), [menu.surface]);
    let heard = app.heard(&mut server);
    assert_eq!(states(&heard, win), Vec::<Vec<u32>>::new());
    assert_eq!(typed(&mut shelf.hand, &mut server), 2);
    assert_eq!(typed(&mut app, &mut server), 0);
    server.pointer_to(650.0, 60.0);
    assert_eq!(clicked(&mut shelf.hand, &mut server), 2);
    server.pointer_to(300.0, 500.0);
    app.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    let heard = shelf.hand.heard(&mut server);
    assert!(told(&heard, &menu).done);
    server.button(MOUSE, LEFT, false);
    let heard = app.heard(&mut server);
    assert_eq!(app.pointer_heard(&heard, BUTTON).len(), 0);
    assert_eq!(keys_on(&app, &heard), [win.surface]);
    assert!(server.windows().popups().is_empty());
    assert_eq!(typed(&mut app, &mut server), 2);
    assert_eq!(clicked(&mut app, &mut server), 2);
}

#[test]
fn a_menu_that_asks_for_the_keys_before_the_bar_took_it_holds_them_once_it_did() {
    let (mut server, _app, _, mut shelf, bar) = bar_over_a_window("popped-early");
    server.pointer_to(600.0, 10.0);
    shelf.hand.heard(&mut server);
    let press = pressed(&mut shelf, &mut server);
    let positioner = shelf.hand.app.positioner((100, 100), (600, 20), true);
    for (serial, held) in [(press + 1000, false), (press, true)] {
        let menu = shelf.hand.app.unsaid_menu(0, positioner);
        let seat = shelf.hand.seat;
        shelf.send(menu.popup, GRAB, &[seat, serial]);
        shelf.send(bar.role, GET_POPUP, &[menu.popup]);
        shelf.hand.app.easel.commit(menu.surface);
        let mut heard = shelf.hand.heard(&mut server);
        assert_eq!(told(&heard, &menu).done, !held);
        if held {
            drawn(&mut shelf.hand, &heard, &menu);
            heard.extend(shelf.hand.heard(&mut server));
            assert_eq!(keys_on(&shelf.hand, &heard), [menu.surface]);
        }
    }
}

#[test]
fn a_menu_of_a_launcher_gives_the_launcher_its_keys_back_when_a_click_closes_it() {
    let (mut server, mut app, _, mut shelf, _) = bar_over_a_window("popped-launcher");
    let asks = super::paneled::Asks {
        typing: 2,
        ..LAUNCHER
    };
    let (launcher, _) = shelf.shows(&mut server, asks);
    server.pointer_to(640.0, 360.0);
    shelf.hand.heard(&mut server);
    let serial = pressed(&mut shelf, &mut server);
    assert_eq!(typed(&mut shelf.hand, &mut server), 2);
    let menu = asked(&mut shelf, launcher, (10, 10));
    grabbed(&mut shelf.hand, &menu, serial);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(keys_on(&shelf.hand, &heard), [menu.surface]);
    drawn(&mut shelf.hand, &heard, &menu);
    shelf.hand.heard(&mut server);
    server.pointer_to(20.0, 700.0);
    app.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    let heard = shelf.hand.heard(&mut server);
    assert!(told(&heard, &menu).done);
    assert_eq!(keys_on(&shelf.hand, &heard), [launcher.surface]);
    assert_eq!(typed(&mut shelf.hand, &mut server), 2);
    assert_eq!(clicked(&mut app, &mut server), 2);
    assert_eq!(typed(&mut app, &mut server), 2);
}

#[test]
fn a_menu_asked_for_with_a_press_the_bar_never_heard_ends() {
    let (mut server, _app, _, mut shelf, bar) = bar_over_a_window("popped-unheard");
    server.pointer_to(600.0, 10.0);
    shelf.hand.heard(&mut server);
    let serial = pressed(&mut shelf, &mut server);
    let menu = asked(&mut shelf, bar, (600, 20));
    grabbed(&mut shelf.hand, &menu, serial.wrapping_add(1000));
    let heard = shelf.hand.heard(&mut server);
    assert!(told(&heard, &menu).done);
    assert!(server.windows().popups().is_empty());
}

#[test]
fn menus_of_a_bar_end_with_the_bar_and_with_its_screen() {
    let (mut server, _app, _, mut shelf, bar) = bar_over_a_window("popped-gone");
    let tip = tooltip(&mut shelf, &mut server, bar, (100, 20));
    let (menu, _) = held(&mut shelf, &mut server, bar, 600);
    assert_eq!(server.windows().popups().len(), 2);
    shelf.send(bar.role, GONE, &[]);
    let heard = shelf.hand.heard(&mut server);
    assert!(told(&heard, &tip).done);
    assert!(told(&heard, &menu).done);
    assert!(server.windows().popups().is_empty());
    assert!(server.hands.input().menus().is_empty());
    let (bar, _) = shelf.shows(&mut server, BAR);
    let tip = tooltip(&mut shelf, &mut server, bar, (100, 20));
    show(&mut server, &[two()]);
    let heard = shelf.hand.heard(&mut server);
    assert!(told(&heard, &tip).done);
    assert!(server.windows().popups().is_empty());
    assert_eq!(
        server.windows().panels().first().unwrap().on.unwrap().0,
        two().place.0
    );
}

#[test]
fn a_menu_of_a_bar_on_the_second_screen_is_drawn_and_told_only_there() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "popped-second");
    let output = shelf.outputs[1];
    let on_second = super::paneled::Asks { output, ..BAR };
    let (bar, _) = shelf.shows(&mut server, on_second);
    let positioner = shelf.hand.app.positioner((100, 100), (-300, 20), false);
    let tip = shelf.hand.app.unsaid_menu(0, positioner);
    shelf.send(bar.role, GET_POPUP, &[tip.popup]);
    shelf.hand.app.easel.commit(tip.surface);
    let heard = shelf.hand.heard(&mut server);
    drawn(&mut shelf.hand, &heard, &tip);
    let mut heard = shelf.hand.heard(&mut server);
    for (x, told) in [
        (-300, vec![]),
        (-60, vec![(0, output)]),
        (-40, vec![]),
        (-300, vec![(1, output)]),
        (20, vec![(0, output)]),
    ] {
        let there = shelf.hand.app.positioner((100, 100), (x, 20), false);
        shelf.send(tip.popup, REPOSITION, &[there, 1]);
        heard.extend(shelf.hand.heard(&mut server));
        let outputs: Vec<(u32, u32)> = heard
            .drain(..)
            .filter(|(from, _, _)| *from == tip.surface)
            .filter(|(_, opcode, _)| *opcode < 2)
            .map(|(_, opcode, body)| (opcode, word(&body, 0)))
            .collect();
        assert_eq!(outputs, told, "at {x}");
        assert!(on_screen(&server, one()).is_empty());
        assert_eq!(on_screen(&server, two()), [bar.surface, tip.surface]);
    }
    let there = shelf.hand.app.positioner((100, 100), (-60, 20), false);
    shelf.send(tip.popup, REPOSITION, &[there, 1]);
    shelf.hand.heard(&mut server);
    server.pointer_to(1250.0, 60.0);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(shelf.hand.pointer_heard(&heard, ENTER).len(), 0);
}

#[test]
fn a_popup_put_elsewhere_before_a_bar_takes_it_is_told_the_newest_place_first() {
    let (mut server, _app, _, mut shelf, bar) = bar_over_a_window("popped-early-move");
    let first = shelf.hand.app.positioner((100, 100), (0, 0), true);
    let tip = shelf.hand.app.unsaid_menu(0, first);
    for (at, token) in [((200, 100), 5), ((100, 50), 6)] {
        let elsewhere = shelf.hand.app.positioner((60, 40), at, true);
        shelf.send(tip.popup, REPOSITION, &[elsewhere, token]);
    }
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(told(&heard, &tip), Told::default());
    shelf.send(bar.role, GET_POPUP, &[tip.popup]);
    shelf.hand.app.easel.commit(tip.surface);
    let told = told(&shelf.hand.heard(&mut server), &tip);
    assert_eq!(told.repositioned, [6]);
    assert_eq!(told.places, [(110, 60, 60, 40)]);
    assert_eq!(told.serials.len(), 1);
    assert!(!told.done);
}

#[test]
fn a_popup_that_lost_its_picture_stays_ended_when_a_bar_takes_it_again() {
    let (mut server, _app, _, mut shelf, bar) = bar_over_a_window("popped-again");
    let tip = tooltip(&mut shelf, &mut server, bar, (100, 20));
    let elsewhere = shelf.hand.app.positioner((100, 100), (200, 20), true);
    for token in 0..ASKS {
        shelf.send(tip.popup, REPOSITION, &[elsewhere, token as u32]);
    }
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(told(&heard, &tip).serials.len(), ASKS);
    shelf.hand.app.easel.attach(tip.surface, 0);
    shelf.hand.app.easel.commit(tip.surface);
    let heard = shelf.hand.heard(&mut server);
    assert!(told(&heard, &tip).done);
    for _ in 0..2 {
        shelf.send(bar.role, GET_POPUP, &[tip.popup]);
        shelf.hand.app.easel.commit(tip.surface);
    }
    let raw = shelf.hand.app.easel.desk.wire.read(&mut server);
    assert_eq!(error(&raw), None);
    let told = told(&events(&raw), &tip);
    assert!(told.done);
    assert!(told.serials.is_empty());
    assert!(server.windows().popups().is_empty());
    assert!(server.shell.pops.is_empty());
}

#[test]
fn a_popup_whose_surface_went_before_a_bar_took_it_is_ended_and_in_nobodys_way() {
    let (mut server, mut app, _, mut shelf, bar) = bar_over_a_window("popped-bare");
    let positioner = shelf.hand.app.positioner((100, 100), (100, 20), true);
    let waiting = shelf.hand.app.unsaid_menu(0, positioner);
    shelf.hand.app.easel.destroy(waiting.surface);
    let surface = shelf.hand.app.easel.surface();
    let xdg = shelf.hand.app.easel.desk.wire.id();
    shelf.send(shelf.hand.app.shell, GET_XDG_SURFACE, &[xdg, surface]);
    shelf.hand.app.easel.destroy(surface);
    let popup = shelf.hand.app.easel.desk.wire.id();
    shelf.send(xdg, POPUP, &[popup, 0, positioner]);
    let late = Menu {
        surface,
        xdg,
        popup,
    };
    shelf.hand.heard(&mut server);
    server.pointer_to(150.0, 80.0);
    for tip in [waiting, late] {
        shelf.send(bar.role, GET_POPUP, &[tip.popup]);
        let raw = shelf.hand.app.easel.desk.wire.read(&mut server);
        assert_eq!(error(&raw), None);
        assert!(told(&events(&raw), &tip).done);
        assert!(server.windows().popups().is_empty());
        assert_eq!(clicked(&mut app, &mut server), 2);
    }
}

#[test]
fn a_popup_that_goes_gives_its_picture_back_while_its_surface_stays() {
    let (mut server, _app, _, mut shelf, bar) = bar_over_a_window("popped-back");
    let tip = tooltip(&mut shelf, &mut server, bar, (100, 20));
    let mine = shelf.hand.app.picture(40, 20);
    shelf.hand.app.easel.gives(tip.surface, mine);
    let raw = shelf.hand.app.easel.desk.wire.read(&mut server);
    assert_eq!(times_heard_from(&raw, mine), 0);
    shelf.send(tip.popup, 0, &[]);
    let raw = shelf.hand.app.easel.desk.wire.read(&mut server);
    assert_eq!(times_heard_from(&raw, mine), 1);
    shelf.send(tip.xdg, 0, &[]);
    shelf.send(tip.surface, 0, &[]);
    let raw = shelf.hand.app.easel.desk.wire.read(&mut server);
    assert_eq!(times_heard_from(&raw, mine), 0);
    assert_eq!(error(&raw), None);
}

#[test]
fn a_surface_that_has_a_popup_gets_no_second_one_until_the_first_is_gone() {
    let (mut server, mut app, win, mut shelf, bar) = bar_over_a_window("popped-twice");
    let first = tooltip(&mut shelf, &mut server, bar, (100, 20));
    shelf.send(first.popup, 0, &[]);
    let positioner = shelf.hand.app.positioner((100, 100), (400, 20), true);
    let popup = shelf.hand.app.easel.desk.wire.id();
    shelf.send(first.xdg, POPUP, &[popup, 0, positioner]);
    shelf.send(bar.role, GET_POPUP, &[popup]);
    server.pointer_to(450.0, 80.0);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(server.windows().popups().len(), 1);
    assert_eq!(on_screen(&server, one()), [win.surface, bar.surface]);
    assert!(shelf.hand.pointer_heard(&heard, ENTER).is_empty());
    let menu = Menu { popup, ..first };
    shelf.hand.app.easel.commit(menu.surface);
    let heard = shelf.hand.heard(&mut server);
    drawn(&mut shelf.hand, &heard, &menu);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(on_screen(&server, one()).last(), Some(&menu.surface));
    let entered = shelf.hand.pointer_heard(&heard, ENTER);
    assert_eq!(surface_of(entered.last().unwrap()), menu.surface);
    let second = shelf.hand.app.easel.desk.wire.id();
    shelf.send(first.xdg, POPUP, &[second, 0, positioner]);
    let raw = shelf.hand.app.easel.desk.wire.read(&mut server);
    assert_eq!(error(&raw).map(|(code, _)| code), Some(ALREADY_CONSTRUCTED));
    super::wire::hears_all(&mut server);
    assert_eq!(server.clients(), 1);
    assert!(server.windows().popups().is_empty());
    server.pointer_to(150.0, 80.0);
    assert_eq!(clicked(&mut app, &mut server), 2);
}

#[test]
fn a_popup_of_a_bar_holds_the_screens_on_only_while_some_of_it_is_on_its_screen() {
    let mut server = both();
    server.offers_idle();
    let mut shelf = Shelf::new(&mut server, "popped-awake");
    let output = shelf.outputs[1];
    let on_second = super::paneled::Asks { output, ..BAR };
    let (bar, _) = shelf.shows(&mut server, on_second);
    let beside = shelf.hand.app.positioner((100, 100), (-300, 20), false);
    let tip = shelf.hand.app.unsaid_menu(0, beside);
    shelf.send(bar.role, GET_POPUP, &[tip.popup]);
    shelf.hand.app.easel.commit(tip.surface);
    let heard = shelf.hand.heard(&mut server);
    drawn(&mut shelf.hand, &heard, &tip);
    let desk = &mut shelf.hand.app.easel.desk;
    let idle = desk.door(&mut server, "zwp_idle_inhibit_manager_v1", 1);
    let holder = desk.wire.id();
    shelf.send(idle, 1, &[holder, tip.surface]);
    shelf.hand.heard(&mut server);
    let lit = [one(), two()];
    assert!(!server.holds_screens_on(&lit));
    let partly = shelf.hand.app.positioner((100, 100), (-60, 20), false);
    shelf.send(tip.popup, REPOSITION, &[partly, 1]);
    shelf.hand.heard(&mut server);
    assert!(server.holds_screens_on(&lit));
    assert!(!server.holds_screens_on(&[one()]));
}

#[test]
fn a_popup_that_has_a_parent_stays_where_it_is_when_a_panel_asks_for_it() {
    let (mut server, _app, _, mut shelf, bar) = bar_over_a_window("popped-twice");
    let win = shelf.hand.shows(&mut server, 400, 300);
    let positioner = shelf.hand.app.positioner((100, 100), (0, 0), true);
    let menu = shelf.hand.app.unsaid_menu(win.xdg, positioner);
    shelf.hand.app.easel.commit(menu.surface);
    shelf.send(bar.role, GET_POPUP, &[menu.popup]);
    let tip = tooltip(&mut shelf, &mut server, bar, (100, 20));
    shelf.send(bar.role, GET_POPUP, &[tip.popup]);
    let heard = shelf.hand.heard(&mut server);
    assert!(!told(&heard, &menu).done);
    assert!(!told(&heard, &tip).done);
    let popups = server.windows().popups();
    assert_eq!(popups.len(), 2);
    let above: Vec<bool> = popups
        .iter()
        .map(|popup| matches!(popup.above, Part::Panel(_)))
        .collect();
    assert_eq!(above, [false, true]);
}

#[test]
fn a_popup_that_nobody_took_costs_its_app_the_connection_and_nobody_else() {
    let (mut server, mut app, _, mut shelf, _) = bar_over_a_window("popped-orphan");
    let positioner = shelf.hand.app.positioner((100, 100), (0, 0), true);
    let menu = shelf.hand.app.unsaid_menu(0, positioner);
    shelf.hand.app.easel.commit(menu.surface);
    let heard = shelf.hand.app.easel.desk.wire.read(&mut server);
    assert!(error(&heard).is_some());
    super::wire::hears_all(&mut server);
    assert_eq!(server.clients(), 1);
    assert_eq!(typed(&mut app, &mut server), 2);
}

#[test]
fn a_menu_of_a_bar_closes_when_a_new_window_or_a_launcher_takes_the_keys() {
    let (mut server, mut app, _, mut shelf, bar) = bar_over_a_window("popped-taken");
    let (menu, _) = held(&mut shelf, &mut server, bar, 600);
    app.shows(&mut server, 200, 100);
    let heard = shelf.hand.heard(&mut server);
    assert!(told(&heard, &menu).done);
    assert_eq!(typed(&mut app, &mut server), 2);
    let (menu, _) = held(&mut shelf, &mut server, bar, 600);
    let (launcher, heard) = shelf.shows(&mut server, LAUNCHER);
    assert!(told(&heard, &menu).done);
    assert_eq!(keys_on(&shelf.hand, &heard), [launcher.surface]);
    assert_eq!(typed(&mut shelf.hand, &mut server), 2);
}

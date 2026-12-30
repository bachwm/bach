use super::hands::{BUTTON, ENTER, FOCUSED, Hand, Heard, LEAVE, LEFT, MOUSE, RIGHT};
use super::lifecycle::server;
use super::toplevels::{Menu, lit, told};
use super::wire::{word, words};
use super::*;
use bach_model::DeviceId;

pub(super) fn surface_of(body: &[u8]) -> u32 {
    word(body, 4)
}

pub(super) fn grabbed(hand: &mut Hand, menu: &Menu, serial: u32) {
    let seat = hand.seat;
    hand.app
        .easel
        .desk
        .wire
        .send(menu.popup, 1, &words(&[seat, serial]));
    hand.app.easel.commit(menu.surface);
}

pub(super) fn drawn(hand: &mut Hand, heard: &Heard, menu: &Menu) {
    let serial = told(heard, menu).serials[0];
    hand.app
        .easel
        .desk
        .wire
        .send(menu.xdg, 4, &words(&[serial]));
    let buffer = hand.app.picture(100, 100);
    hand.app.easel.gives(menu.surface, buffer);
}

fn clicked(hand: &mut Hand, server: &mut Server) -> u32 {
    server.button(MOUSE, LEFT, true);
    let heard = hand.heard(server);
    let pressed = hand.pointer_heard(&heard, BUTTON);
    word(pressed.last().unwrap(), 0)
}

pub(super) fn opened(hand: &mut Hand, above: u32, anchor: (i32, i32)) -> Menu {
    let positioner = hand.app.positioner((100, 100), anchor, true);
    hand.app.unsaid_menu(above, positioner)
}

#[test]
fn a_menu_asked_for_with_a_click_holds_the_keys_and_a_click_elsewhere_closes_it() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-held");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    let serial = clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial);
    let heard = hand.heard(&mut server);
    assert!(!told(&heard, &menu).done);
    let entered: Vec<u32> = hand
        .keyboard_heard(&heard, FOCUSED)
        .iter()
        .map(|body| surface_of(body))
        .collect();
    assert_eq!(entered, [menu.surface]);
    assert_eq!(server.hands.input().menus().len(), 1);
    drawn(&mut hand, &heard, &menu);
    let heard = hand.heard(&mut server);
    let entered: Vec<u32> = hand
        .pointer_heard(&heard, ENTER)
        .iter()
        .map(|body| surface_of(body))
        .collect();
    assert_eq!(entered, [menu.surface]);
    server.pointer_to(900.0, 700.0);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, LEAVE).len(), 1);
    server.button(MOUSE, LEFT, true);
    let heard = hand.heard(&mut server);
    assert!(told(&heard, &menu).done);
    assert!(hand.pointer_heard(&heard, BUTTON).is_empty());
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    assert!(hand.pointer_heard(&heard, BUTTON).is_empty());
    assert!(server.windows().popups().is_empty());
    assert!(server.hands.input().menus().is_empty());
}

#[test]
fn a_grab_with_a_serial_the_app_never_heard_ends_the_menu() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-unheard");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    let serial = clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial.wrapping_add(1000));
    let heard = hand.heard(&mut server);
    assert!(told(&heard, &menu).done);
    assert!(server.windows().popups().is_empty());
    assert!(hand.keyboard_heard(&heard, FOCUSED).is_empty());
}

#[test]
fn a_grab_with_the_serial_of_a_release_ends_the_menu() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-released");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    let released = word(hand.pointer_heard(&heard, BUTTON).last().unwrap(), 0);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, released);
    let heard = hand.heard(&mut server);
    assert!(told(&heard, &menu).done);
    assert!(server.hands.input().menus().is_empty());
}

#[test]
fn a_menu_opened_on_a_press_hears_the_pointer_and_the_release_over_it() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-press");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    let serial = clicked(&mut hand, &mut server);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial);
    let heard = hand.heard(&mut server);
    drawn(&mut hand, &heard, &menu);
    let heard = hand.heard(&mut server);
    let entered: Vec<u32> = hand
        .pointer_heard(&heard, ENTER)
        .iter()
        .map(|body| surface_of(body))
        .collect();
    assert_eq!(entered, [menu.surface]);
    server.pointer_to(350.0, 300.0);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, 2).len(), 1);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    let released = hand.pointer_heard(&heard, BUTTON);
    assert_eq!(released.len(), 1);
    assert_eq!(word(&released[0], 12), 0);
    assert!(!told(&heard, &menu).done);
    assert_eq!(server.hands.input().menus().len(), 1);
}

#[test]
fn a_submenu_asked_for_with_a_key_takes_the_keys_and_closing_it_gives_them_back() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-key");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    let serial = clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial);
    hand.heard(&mut server);
    server.key_from(DeviceId(2), 106, true);
    let heard = hand.heard(&mut server);
    let key = hand.keyboard_heard(&heard, 3);
    let serial = word(&key[0], 0);
    server.key_from(DeviceId(2), 106, false);
    let submenu = opened(&mut hand, menu.xdg, (90, 0));
    grabbed(&mut hand, &submenu, serial);
    let heard = hand.heard(&mut server);
    assert!(!told(&heard, &submenu).done);
    let entered: Vec<u32> = hand
        .keyboard_heard(&heard, FOCUSED)
        .iter()
        .map(|body| surface_of(body))
        .collect();
    assert_eq!(entered, [submenu.surface]);
    hand.app.easel.destroy(submenu.popup);
    hand.app.easel.destroy(submenu.xdg);
    let heard = hand.heard(&mut server);
    let entered: Vec<u32> = hand
        .keyboard_heard(&heard, FOCUSED)
        .iter()
        .map(|body| surface_of(body))
        .collect();
    assert_eq!(entered, [menu.surface]);
    assert_eq!(server.hands.input().menus().len(), 1);
}

#[test]
fn a_press_counts_for_a_menu_only_for_an_app_that_holds_what_heard_it() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-unheld");
    hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    let keyboard = hand.keyboard;
    hand.app.easel.desk.wire.send(keyboard, 0, &[]);
    hand.heard(&mut server);
    let before = server.hands.presses_heard();
    server.key_from(DeviceId(2), 30, true);
    server.key_from(DeviceId(2), 30, false);
    assert_eq!(server.hands.presses_heard(), before);
    clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    assert_eq!(server.hands.presses_heard(), before + 1);
    let pointer = hand.pointer;
    hand.app.easel.desk.wire.send(pointer, 1, &[]);
    hand.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    assert_eq!(server.hands.presses_heard(), before + 1);
}

#[test]
fn a_key_already_held_on_another_keyboard_counts_for_no_menu() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-twice");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    let before = server.hands.presses_heard();
    server.key_from(DeviceId(2), 30, true);
    assert_eq!(server.hands.presses_heard(), before + 1);
    let heard = hand.heard(&mut server);
    let serial = word(&hand.keyboard_heard(&heard, 3)[0], 0);
    server.key_from(DeviceId(3), 30, true);
    let heard = hand.heard(&mut server);
    assert!(hand.keyboard_heard(&heard, 3).is_empty());
    assert_eq!(server.hands.presses_heard(), before + 1);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial.wrapping_add(1));
    let heard = hand.heard(&mut server);
    assert!(told(&heard, &menu).done);
    assert!(server.hands.input().menus().is_empty());
}

#[test]
fn a_button_let_go_off_the_menus_window_is_let_go_and_the_next_click_ends_its_hold() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-right");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    server.button(MOUSE, RIGHT, true);
    let heard = hand.heard(&mut server);
    let serial = word(hand.pointer_heard(&heard, BUTTON).last().unwrap(), 0);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial);
    hand.heard(&mut server);
    assert_eq!(server.hands.input().menus().len(), 1);
    server.pointer_to(900.0, 700.0);
    server.button(MOUSE, RIGHT, false);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    assert!(server.hands.input().menus().is_empty());
    server.pointer_to(320.0, 270.0);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    hand.heard(&mut server);
    server.pointer_to(900.0, 700.0);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, LEAVE).len(), 1);
}

#[test]
fn a_press_on_a_menu_dragged_onto_its_window_is_heard_by_the_window() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-drag");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(500.0, 450.0);
    let serial = clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial);
    let heard = hand.heard(&mut server);
    drawn(&mut hand, &heard, &menu);
    server.pointer_to(320.0, 270.0);
    hand.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, BUTTON).len(), 1);
    server.pointer_to(600.0, 500.0);
    let heard = hand.heard(&mut server);
    let entered: Vec<u32> = hand
        .pointer_heard(&heard, ENTER)
        .iter()
        .map(|body| surface_of(body))
        .collect();
    assert_eq!(entered, [win.surface]);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, BUTTON).len(), 1);
    assert_eq!(server.hands.input().menus().len(), 1);
}

#[test]
fn a_window_that_loses_its_picture_ends_its_submenu_before_its_menu() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-unmapped");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    let serial = clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial);
    let heard = hand.heard(&mut server);
    drawn(&mut hand, &heard, &menu);
    hand.heard(&mut server);
    server.key_from(DeviceId(2), 106, true);
    let heard = hand.heard(&mut server);
    let serial = word(&hand.keyboard_heard(&heard, 3)[0], 0);
    server.key_from(DeviceId(2), 106, false);
    let submenu = opened(&mut hand, menu.xdg, (90, 0));
    grabbed(&mut hand, &submenu, serial);
    hand.heard(&mut server);
    assert_eq!(server.hands.input().menus().len(), 2);
    hand.app.easel.gives(win.surface, 0);
    let heard = hand.heard(&mut server);
    let ended: Vec<u32> = heard
        .iter()
        .filter(|(from, opcode, _)| *opcode == 1 && (*from == menu.popup || *from == submenu.popup))
        .map(|(from, _, _)| *from)
        .collect();
    assert_eq!(ended, [submenu.popup, menu.popup]);
    assert!(server.hands.input().menus().is_empty());
}

#[test]
fn a_menu_ended_at_once_is_told_so_once_though_it_asks_for_the_keys() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-once");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    let serial = clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    server.screens(&[]);
    hand.heard(&mut server);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial);
    let heard = hand.heard(&mut server);
    let ended = heard
        .iter()
        .filter(|(from, opcode, _)| *from == menu.popup && *opcode == 1)
        .count();
    assert_eq!(ended, 1);
    assert!(server.shell.pops.is_empty());
}

#[test]
fn a_button_held_on_a_menu_that_a_click_elsewhere_ends_is_let_go_with_it() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-held-right");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(500.0, 450.0);
    let serial = clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial);
    let heard = hand.heard(&mut server);
    drawn(&mut hand, &heard, &menu);
    server.pointer_to(320.0, 270.0);
    hand.heard(&mut server);
    server.button(MOUSE, RIGHT, true);
    server.pointer_to(900.0, 700.0);
    server.button(MOUSE, LEFT, true);
    assert!(server.hands.input().menus().is_empty());
    server.button(MOUSE, RIGHT, false);
    server.button(MOUSE, LEFT, false);
    server.pointer_to(500.0, 450.0);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    hand.heard(&mut server);
    server.pointer_to(900.0, 700.0);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, LEAVE).len(), 1);
}

#[test]
fn a_menu_whose_surface_goes_gives_the_keys_back_and_is_not_ended_again() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-surface-gone");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(320.0, 270.0);
    let serial = clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial);
    let heard = hand.heard(&mut server);
    drawn(&mut hand, &heard, &menu);
    hand.heard(&mut server);
    assert_eq!(server.hands.input().menus().len(), 1);
    hand.app.easel.destroy(menu.surface);
    let heard = hand.heard(&mut server);
    let entered: Vec<u32> = hand
        .keyboard_heard(&heard, FOCUSED)
        .iter()
        .map(|body| surface_of(body))
        .collect();
    assert_eq!(entered, [win.surface]);
    assert!(server.hands.input().menus().is_empty());
    assert!(server.windows().popups().is_empty());
    assert!(server.shell.pops.is_empty());
    hand.app.easel.destroy(menu.popup);
    hand.app.easel.destroy(menu.xdg);
    let mut ended = heard
        .iter()
        .filter(|(from, opcode, _)| *from == menu.popup && *opcode == 1)
        .count();
    let heard = hand.heard(&mut server);
    ended += heard
        .iter()
        .filter(|(from, opcode, _)| *from == menu.popup && *opcode == 1)
        .count();
    assert_eq!(ended, 0);
    assert!(server.hands.input().menus().is_empty());
}

#[test]
fn a_button_held_on_a_menu_that_goes_just_before_another_menu_is_let_go() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "menu-swapped");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(500.0, 450.0);
    let serial = clicked(&mut hand, &mut server);
    server.button(MOUSE, LEFT, false);
    let menu = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &menu, serial);
    let heard = hand.heard(&mut server);
    drawn(&mut hand, &heard, &menu);
    server.pointer_to(320.0, 270.0);
    hand.heard(&mut server);
    server.button(MOUSE, RIGHT, true);
    let heard = hand.heard(&mut server);
    let serial = word(hand.pointer_heard(&heard, BUTTON).last().unwrap(), 0);
    hand.app.easel.destroy(menu.popup);
    hand.app.easel.destroy(menu.xdg);
    let other = opened(&mut hand, win.xdg, (0, 0));
    grabbed(&mut hand, &other, serial);
    let heard = hand.heard(&mut server);
    assert!(!told(&heard, &other).done);
    server.pointer_to(900.0, 700.0);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    assert!(server.hands.input().menus().is_empty());
    server.button(MOUSE, RIGHT, false);
    server.pointer_to(500.0, 450.0);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    hand.heard(&mut server);
    server.pointer_to(900.0, 700.0);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, LEAVE).len(), 1);
}

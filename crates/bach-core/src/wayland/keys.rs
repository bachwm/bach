use bach_model::{DeviceId, PlaceId, Point, Size, Spot, WindowId};

use super::hands::{FOCUSED, Hand, Heard};
use super::lifecycle::server;
use super::toplevels::{Win, lit};
use super::wire::word;
use super::*;

const BOARD: DeviceId = DeviceId(2);
pub(super) const SUPER: u32 = 125;
pub(super) const SHIFT: u32 = 42;
const TAB: u32 = 15;
const Q: u32 = 16;
pub(super) const RIGHT: u32 = 106;
const KEY: u32 = 3;
const CLOSE: u32 = 1;

pub(super) fn typed(server: &mut Server, held: &[u32], key: u32) {
    for code in held {
        server.key_from(BOARD, *code, true);
    }
    server.key_from(BOARD, key, true);
    server.key_from(BOARD, key, false);
    for code in held.iter().rev() {
        server.key_from(BOARD, *code, false);
    }
}

fn keys(hand: &Hand, heard: &Heard) -> Vec<(u32, u32)> {
    hand.keyboard_heard(heard, KEY)
        .iter()
        .map(|body| (word(body, 8), word(body, 12)))
        .collect()
}

fn entered(hand: &Hand, heard: &Heard) -> Vec<u32> {
    hand.keyboard_heard(heard, FOCUSED)
        .iter()
        .map(|body| word(body, 4))
        .collect()
}

fn closes(heard: &Heard, win: &Win) -> usize {
    heard
        .iter()
        .filter(|(from, opcode, _)| *from == win.top && *opcode == CLOSE)
        .count()
}

fn top(server: &Server) -> Option<WindowId> {
    server.windows().stack().last().map(|window| window.id)
}

#[test]
fn super_tab_brings_the_lowest_window_up_with_the_keyboard_and_the_app_hears_no_tab() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "keys-next");
    let first = hand.shows(&mut server, 400, 300);
    let second = hand.shows(&mut server, 300, 200);
    let lowest = server.windows().stack().first().map(|window| window.id);
    typed(&mut server, &[SUPER], TAB);
    let heard = hand.heard(&mut server);
    assert_eq!(top(&server), lowest);
    assert_eq!(entered(&hand, &heard), [first.surface]);
    assert_eq!(keys(&hand, &heard), [(SUPER, 1), (SUPER, 0)]);
    typed(&mut server, &[SUPER], TAB);
    let heard = hand.heard(&mut server);
    assert_eq!(entered(&hand, &heard), [second.surface]);
    typed(&mut server, &[], TAB);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(TAB, 1), (TAB, 0)]);
}

#[test]
fn super_shift_q_asks_only_the_window_with_the_keyboard_to_close() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "keys-close");
    let first = hand.shows(&mut server, 400, 300);
    let second = hand.shows(&mut server, 300, 200);
    typed(&mut server, &[SUPER, SHIFT], Q);
    let heard = hand.heard(&mut server);
    assert_eq!(closes(&heard, &second), 1);
    assert_eq!(closes(&heard, &first), 0);
    assert!(keys(&hand, &heard).iter().all(|(code, _)| *code != Q));
    assert_eq!(server.windows().len(), 2);
    typed(&mut server, &[SHIFT], Q);
    let heard = hand.heard(&mut server);
    assert_eq!(closes(&heard, &second), 0);
    assert_eq!(
        keys(&hand, &heard),
        [(SHIFT, 1), (Q, 1), (Q, 0), (SHIFT, 0)]
    );
}

#[test]
fn super_shift_right_sends_the_window_to_the_middle_of_the_next_screen_and_tells_it() {
    let mut server = server();
    let two = [
        Spot {
            place: PlaceId(1),
            at: Point { x: 0, y: 0 },
            size: Size {
                width: 1000,
                height: 800,
            },
        },
        Spot {
            place: PlaceId(2),
            at: Point { x: 1000, y: 0 },
            size: Size {
                width: 640,
                height: 480,
            },
        },
    ];
    server.screens(&two);
    let mut hand = Hand::new(&mut server, "keys-onward");
    let win = hand.shows(&mut server, 400, 300);
    let id = top(&server).unwrap();
    typed(&mut server, &[SUPER, SHIFT], RIGHT);
    let heard = hand.heard(&mut server);
    let drawn = server.windows().drawn();
    let stands = drawn
        .iter()
        .find(|d| d.part == bach_model::Part::Window(id));
    assert_eq!(
        stands.map(|d| (d.on, d.at)),
        Some((PlaceId(2), Point { x: 1120, y: 90 }))
    );
    let bounds: Vec<(u32, u32)> = heard
        .iter()
        .filter(|(from, opcode, _)| *from == win.top && *opcode == 2)
        .map(|(_, _, body)| (word(body, 0), word(body, 4)))
        .collect();
    assert_eq!(bounds, [(640, 480)]);
    assert!(keys(&hand, &heard).iter().all(|(code, _)| *code != RIGHT));
    typed(&mut server, &[SUPER, SHIFT], RIGHT);
    let drawn = server.windows().drawn();
    let stands = drawn
        .iter()
        .find(|d| d.part == bach_model::Part::Window(id));
    assert_eq!(stands.map(|d| d.on), Some(PlaceId(1)));
}

#[test]
fn a_bound_key_still_held_at_a_console_switch_is_let_go_unheard() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "keys-away");
    hand.shows(&mut server, 400, 300);
    server.key_from(BOARD, SUPER, true);
    server.key_from(BOARD, TAB, true);
    server.hands_away();
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(SUPER, 1), (SUPER, 0)]);
    server.key_from(BOARD, TAB, true);
    server.key_from(BOARD, TAB, false);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(TAB, 1), (TAB, 0)]);
}

#[test]
fn a_bound_key_held_on_two_keyboards_is_let_go_unheard_and_the_next_press_is_the_app_s() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "keys-two");
    hand.shows(&mut server, 400, 300);
    hand.shows(&mut server, 300, 200);
    let other = DeviceId(3);
    server.key_from(BOARD, SUPER, true);
    server.key_from(BOARD, TAB, true);
    server.key_from(other, TAB, true);
    server.key_from(BOARD, TAB, false);
    server.key_from(other, TAB, false);
    server.key_from(BOARD, SUPER, false);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(SUPER, 1), (SUPER, 0)]);
    server.key_from(BOARD, TAB, true);
    server.key_from(BOARD, TAB, false);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(TAB, 1), (TAB, 0)]);
}

#[test]
fn super_shift_q_closes_with_a_russian_layout_alone_or_beside_a_latin_one() {
    for layout in ["ru", "ru,us"] {
        let mut server = server();
        server.screens(&lit(1000, 800));
        server.keyboard(Some(&bach_config::Keyboard {
            layout: Some(layout.to_owned()),
            ..bach_config::Keyboard::default()
        }));
        let mut hand = Hand::new(&mut server, "keys-russian");
        let win = hand.shows(&mut server, 400, 300);
        typed(&mut server, &[SUPER, SHIFT], Q);
        let heard = hand.heard(&mut server);
        assert_eq!(closes(&heard, &win), 1, "{layout}");
        assert!(
            keys(&hand, &heard).iter().all(|(code, _)| *code != Q),
            "{layout}"
        );
        typed(&mut server, &[SHIFT], Q);
        let heard = hand.heard(&mut server);
        assert_eq!(closes(&heard, &win), 0, "{layout}");
        assert_eq!(
            keys(&hand, &heard),
            [(SHIFT, 1), (Q, 1), (Q, 0), (SHIFT, 0)],
            "{layout}"
        );
    }
}

#[test]
fn super_tab_tells_a_window_still_waiting_for_its_picture_the_room_of_its_new_screen() {
    let mut server = server();
    let two = [
        Spot {
            place: PlaceId(1),
            at: Point { x: 0, y: 0 },
            size: Size {
                width: 1000,
                height: 800,
            },
        },
        Spot {
            place: PlaceId(2),
            at: Point { x: 1000, y: 0 },
            size: Size {
                width: 640,
                height: 480,
            },
        },
    ];
    server.screens(&two);
    let mut hand = Hand::new(&mut server, "keys-waiting");
    hand.shows(&mut server, 400, 300);
    hand.shows(&mut server, 300, 200);
    typed(&mut server, &[SUPER, SHIFT], RIGHT);
    hand.heard(&mut server);
    let waiting = hand.app.window();
    hand.app.easel.commit(waiting.surface);
    let rooms = |heard: &Heard| -> Vec<(u32, u32)> {
        heard
            .iter()
            .filter(|(from, opcode, _)| *from == waiting.top && *opcode == 2)
            .map(|(_, _, body)| (word(body, 0), word(body, 4)))
            .collect()
    };
    let heard = hand.heard(&mut server);
    assert_eq!(rooms(&heard), [(1000, 800)]);
    typed(&mut server, &[SUPER], TAB);
    let heard = hand.heard(&mut server);
    assert_eq!(rooms(&heard), [(640, 480)]);
}

#[test]
fn with_a_layout_whose_q_stands_elsewhere_the_key_at_q_s_place_is_the_app_s() {
    const AT_Q_ELSEWHERE: u32 = 43;
    let mut server = server();
    server.screens(&lit(1000, 800));
    server.keyboard(Some(&bach_config::Keyboard {
        layout: Some("lt".to_owned()),
        variant: Some("std".to_owned()),
        ..bach_config::Keyboard::default()
    }));
    let mut hand = Hand::new(&mut server, "keys-lithuanian");
    let win = hand.shows(&mut server, 400, 300);
    typed(&mut server, &[SUPER, SHIFT], Q);
    let heard = hand.heard(&mut server);
    assert_eq!(closes(&heard, &win), 0);
    assert_eq!(
        keys(&hand, &heard),
        [
            (SUPER, 1),
            (SHIFT, 1),
            (Q, 1),
            (Q, 0),
            (SHIFT, 0),
            (SUPER, 0)
        ]
    );
    typed(&mut server, &[SUPER, SHIFT], AT_Q_ELSEWHERE);
    let heard = hand.heard(&mut server);
    assert_eq!(closes(&heard, &win), 1);
    assert!(
        keys(&hand, &heard)
            .iter()
            .all(|(code, _)| *code != AT_Q_ELSEWHERE)
    );
}

#[test]
fn a_click_that_changes_the_lowest_window_tells_a_waiting_window_its_new_room() {
    let mut server = server();
    let two = [
        Spot {
            place: PlaceId(1),
            at: Point { x: 0, y: 0 },
            size: Size {
                width: 1000,
                height: 800,
            },
        },
        Spot {
            place: PlaceId(2),
            at: Point { x: 1000, y: 0 },
            size: Size {
                width: 640,
                height: 480,
            },
        },
    ];
    server.screens(&two);
    let mut hand = Hand::new(&mut server, "keys-click-home");
    hand.shows(&mut server, 400, 300);
    hand.shows(&mut server, 300, 200);
    typed(&mut server, &[SUPER, SHIFT], RIGHT);
    hand.heard(&mut server);
    let waiting = hand.app.window();
    hand.app.easel.commit(waiting.surface);
    let rooms = |heard: &Heard| -> Vec<(u32, u32)> {
        heard
            .iter()
            .filter(|(from, opcode, _)| *from == waiting.top && *opcode == 2)
            .map(|(_, _, body)| (word(body, 0), word(body, 4)))
            .collect()
    };
    let heard = hand.heard(&mut server);
    assert_eq!(rooms(&heard), [(1000, 800)]);
    server.pointer_to(500.0, 400.0);
    server.button(super::hands::MOUSE, super::hands::LEFT, true);
    server.button(super::hands::MOUSE, super::hands::LEFT, false);
    let heard = hand.heard(&mut server);
    assert_eq!(rooms(&heard), [(640, 480)]);
}

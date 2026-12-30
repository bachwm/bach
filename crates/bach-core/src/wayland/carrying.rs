use std::io::{Read, pipe};
use std::os::fd::AsFd;

use bach_model::{PlaceId, Point, Size, Spot};
use smithay::utils::SERIAL_COUNTER;

use super::clipboard::{Clip, clip, older_clip};
use super::hands::{BUTTON, ENTER, Hand, Heard, LEAVE, LEFT, MOTION, MOUSE, RIGHT};
use super::lifecycle::server;
use super::locking::Locker;
use super::managers::{
    FOCUS, MANAGE_DIRTY, MANAGE_FINISH, MANAGE_START, RENDER_FINISH, SEAT, WINDOW, Wm, of, text_of,
};
use super::menus::{drawn, grabbed};
use super::paneled::{BAR, Shelf};
use super::penned::{Pens, Says, TOUCHES, draws, lifts, tablet_comes, touches};
use super::toplevels::{Win, lit};
use super::wire::{error, text, word, words};
use super::*;

const START_DRAG: u32 = 0;
const OFFER: u32 = 0;
const OVER: u32 = 1;
const OFF: u32 = 2;
const MOVED: u32 = 3;
const DROPPED: u32 = 4;
const TARGET: u32 = 0;
const SEND: u32 = 1;
const CANCELLED: u32 = 2;
const DROP_PERFORMED: u32 = 3;
const FINISHED: u32 = 4;
const ACTION: u32 = 5;
const ACCEPT: u32 = 0;
const RECEIVE: u32 = 1;
const DESTROY: u32 = 2;
const FINISH: u32 = 3;
const SET_ACTIONS: u32 = 4;
const COPY: u32 = 1;
const MOVE: u32 = 2;
const ASK: u32 = 4;
const INVALID_FINISH: u32 = 0;
const INVALID_ACTION: u32 = 2;
const INVALID_ACTION_MASK: u32 = 0;
const USED_SOURCE: u32 = 1;
const ESCAPE: u32 = 1;
const Q: u32 = 16;
const SYM_Q: u32 = 0x71;
const GET_KEY_BINDING: u32 = 3;
const GET_POINTER_BINDING: u32 = 6;
const ENABLE: u32 = 1;
const POINTER_ENTER: u32 = 1;
const POINTER_MOVED: u32 = 6;
const PRESSED: u32 = 0;
const CORNER: Point = Point { x: 0, y: 0 };

pub(super) struct Desk {
    pub(super) server: Server,
    from: Hand,
    pub(super) to: Hand,
    giving: Clip,
    taking: Clip,
    source_win: Win,
    target_win: Win,
    origin: u32,
}

pub(super) fn desk(what: &str) -> Desk {
    let mut server = server();
    server.offers_lock();
    server.screens_and_outputs(
        Some(&lit(1000, 800)),
        Some(&[Lit {
            size: Size {
                width: 1000,
                height: 800,
            },
            ..locking::lit()
        }]),
    );
    let mut to = Hand::new(&mut server, &format!("{what}-to"));
    let target_win = to.shows(&mut server, 400, 300);
    let mut from = Hand::new(&mut server, &format!("{what}-from"));
    let source_win = from.shows(&mut server, 300, 200);
    let taking = clip(&mut to, &mut server);
    let giving = clip(&mut from, &mut server);
    server.pointer_to(500.0, 400.0);
    from.heard(&mut server);
    Desk {
        server,
        from,
        to,
        giving,
        taking,
        source_win,
        target_win,
        origin: source_win.surface,
    }
}

impl Desk {
    fn presses(&mut self) -> u32 {
        self.server.button(MOUSE, LEFT, true);
        let heard = self.from.heard(&mut self.server);
        let pressed = self.from.pointer_heard(&heard, BUTTON);
        word(pressed.last().unwrap(), 0)
    }

    fn lets_go(&mut self) {
        self.server.button(MOUSE, LEFT, false);
    }

    fn source(&mut self) -> u32 {
        self.source_for(Some(COPY))
    }

    fn source_for(&mut self, actions: Option<u32>) -> u32 {
        let wire = &mut self.from.app.easel.desk.wire;
        let source = wire.id();
        wire.send(self.giving.manager, 0, &words(&[source]));
        wire.send(source, 0, &text("text/uri-list"));
        if let Some(actions) = actions {
            wire.send(source, 2, &words(&[actions]));
        }
        source
    }

    fn starts(&mut self, source: u32, icon: u32, serial: u32) {
        let origin = self.origin;
        self.from.app.easel.desk.wire.send(
            self.giving.device,
            START_DRAG,
            &words(&[source, origin, icon, serial]),
        );
    }

    pub(super) fn drags(&mut self) -> u32 {
        self.drags_for(Some(COPY))
    }

    fn drags_for(&mut self, actions: Option<u32>) -> u32 {
        let serial = self.presses();
        let source = self.source_for(actions);
        self.starts(source, 0, serial);
        self.from.heard(&mut self.server);
        assert!(self.server.hands.input().is_carrying());
        source
    }

    fn over_the_target(&mut self) -> (u32, Heard) {
        self.server.pointer_to(320.0, 270.0);
        let heard = self.to.heard(&mut self.server);
        let entered = said(&heard, self.taking.device, OVER);
        assert_eq!(entered.len(), 1);
        assert_eq!(word(&entered[0], 4), self.target_win.surface);
        assert_eq!(
            (word(&entered[0], 8), word(&entered[0], 12)),
            (20 * 256, 20 * 256)
        );
        (word(&entered[0], 16), heard)
    }

    fn accepts(&mut self, offer: u32) {
        self.wants(offer, "text/uri-list");
        self.does(offer, COPY, COPY);
    }

    fn wants(&mut self, offer: u32, kind: &str) {
        let mut accept = words(&[0]);
        accept.extend(text(kind));
        self.asks(offer, ACCEPT, &accept);
    }

    fn refuses(&mut self, offer: u32) {
        self.asks(offer, ACCEPT, &words(&[0, 0]));
    }

    fn does(&mut self, offer: u32, actions: u32, preferred: u32) {
        self.asks(offer, SET_ACTIONS, &words(&[actions, preferred]));
    }

    fn asks(&mut self, offer: u32, opcode: u32, body: &[u8]) -> Heard {
        self.to.app.easel.desk.wire.send(offer, opcode, body);
        self.to.heard(&mut self.server)
    }

    fn breaks(&mut self, offer: u32, opcode: u32, body: &[u8]) -> Option<u32> {
        let (_out, into) = pipe().unwrap();
        let wire = &mut self.to.app.easel.desk.wire;
        if opcode == RECEIVE {
            wire.send_file(offer, opcode, body, into.as_fd());
        } else {
            wire.send(offer, opcode, body);
        }
        error(&wire.read(&mut self.server)).map(|(code, _)| code)
    }

    fn reads(&mut self, offer: u32) -> std::io::PipeReader {
        let (out, into) = pipe().unwrap();
        let wire = &mut self.to.app.easel.desk.wire;
        wire.send_file(offer, RECEIVE, &text("text/uri-list"), into.as_fd());
        drop(into);
        self.to.heard(&mut self.server);
        out
    }

    fn managed(&mut self) -> (Wm, u32, Vec<u32>) {
        let (mut wm, heard) = Wm::binds(&mut self.server);
        let seat = wm.made(&heard, SEAT)[0];
        let windows = wm.made(&heard, WINDOW);
        let source = *windows.last().unwrap();
        wm.wire.send(seat, FOCUS, &words(&[source]));
        self.rounds_end(&mut wm);
        (wm, seat, windows)
    }

    fn binds(&mut self, wm: &mut Wm, seat: u32, how: u32, what: u32) -> u32 {
        let binding = wm.wire.id();
        wm.wire.send(seat, how, &words(&[binding, what, 0]));
        wm.wire.send(wm.manager, MANAGE_DIRTY, &[]);
        wm.heard(&mut self.server);
        wm.wire.send(binding, ENABLE, &[]);
        self.rounds_end(wm);
        binding
    }

    fn rounds_end(&mut self, wm: &mut Wm) -> Heard {
        let mut heard = wm.finish(&mut self.server, MANAGE_FINISH);
        heard.extend(wm.finish(&mut self.server, RENDER_FINISH));
        assert!(error(&wm.wire.take()).is_none());
        heard
    }

    fn all_rounds_end(&mut self, wm: &mut Wm) -> Heard {
        let mut heard = wm.heard(&mut self.server);
        let mut news = heard.clone();
        while wm.says(&news, MANAGE_START) > 0 {
            news = self.rounds_end(wm);
            heard.extend(news.clone());
        }
        heard
    }

    fn told(&mut self, source: u32) -> Vec<Option<String>> {
        targets(&self.from.heard(&mut self.server), source)
    }

    fn ended(&mut self, source: u32) -> Vec<u32> {
        let heard = self.from.heard(&mut self.server);
        assert!(!self.server.hands.input().is_carrying());
        assert!(!self.server.hands.pointer.is_grabbed());
        heard
            .iter()
            .filter(|(from, code, _)| *from == source && *code != ACTION && *code != TARGET)
            .map(|(_, code, _)| *code)
            .collect()
    }
}

fn said(heard: &Heard, object: u32, opcode: u32) -> Vec<Vec<u8>> {
    heard
        .iter()
        .filter(|(from, code, _)| *from == object && *code == opcode)
        .map(|(_, _, body)| body.clone())
        .collect()
}

fn targets(heard: &Heard, source: u32) -> Vec<Option<String>> {
    let told = said(heard, source, TARGET);
    told.iter().map(|body| text_of(body)).collect()
}

#[test]
fn a_file_dragged_from_one_app_is_offered_to_the_one_under_the_pointer_and_handed_over_when_dropped()
 {
    let mut desk = desk("carry-file");
    let source = desk.drags();
    let (offer, heard) = desk.over_the_target();
    assert_eq!(desk.to.pointer_heard(&heard, ENTER).len(), 0);
    let kinds = said(&heard, offer, OFFER);
    assert_eq!(kinds, [text("text/uri-list")]);
    desk.accepts(offer);
    desk.lets_go();
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 1);
    assert_eq!(desk.to.pointer_heard(&heard, BUTTON).len(), 0);
    let entered = desk.to.pointer_heard(&heard, ENTER);
    assert_eq!(entered.len(), 1);
    assert_eq!(word(&entered[0], 4), desk.target_win.surface);
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
    let mut out = desk.reads(offer);
    assert_eq!(desk.ended(source), [SEND]);
    assert_eq!(out.read(&mut [0; 8]).unwrap(), 0);
    desk.asks(offer, FINISH, &[]);
    assert_eq!(desk.ended(source), [FINISHED]);
    desk.asks(offer, DESTROY, &[]);
    assert!(desk.ended(source).is_empty());
    assert_eq!(desk.server.said(), Vec::<String>::new());
}

#[test]
fn a_pen_drags_a_file_from_an_app_that_knows_pens_to_one_that_does_not() {
    let mut desk = desk("carry-pen");
    tablet_comes(&mut desk.server);
    let mut pens = Pens::of(&mut desk.server, &mut desk.from);
    touches(&mut desk.server, (0.5, 0.5));
    let heard = pens.heard(&mut desk.server, &mut desk.from);
    let serial = pens.serial(&heard, TOUCHES);
    let source = desk.source();
    desk.starts(source, 0, serial);
    let heard = pens.heard(&mut desk.server, &mut desk.from);
    assert!(desk.server.hands.input().is_carrying());
    let told = pens.said(&heard);
    assert!(told.contains(&Says::Lifts), "{told:?}");
    assert_eq!(told[told.len() - 2..], [Says::Leaves, Says::Frame]);
    draws(&mut desk.server, (0.34375, 0.34375));
    let heard = desk.to.heard(&mut desk.server);
    let entered = said(&heard, desk.taking.device, OVER);
    assert_eq!(entered.len(), 1);
    assert_eq!(word(&entered[0], 4), desk.target_win.surface);
    desk.accepts(word(&entered[0], 16));
    lifts(&mut desk.server, (0.34375, 0.34375));
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 1);
    assert!(desk.to.pointer_heard(&heard, BUTTON).is_empty());
    assert_eq!(desk.to.pointer_heard(&heard, ENTER).len(), 1);
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
}

#[test]
fn the_app_that_drags_is_told_whether_what_is_under_the_pointer_takes_it() {
    let files = || Some("text/uri-list".to_string());
    let mut desk = desk("carry-told");
    let source = desk.drags();
    desk.server.pointer_to(480.0, 390.0);
    assert_eq!(desk.told(source), []);
    let (offer, _) = desk.over_the_target();
    assert_eq!(desk.told(source), [None]);
    desk.wants(offer, "text/uri-list");
    assert_eq!(desk.told(source), [files()]);
    desk.server.pointer_to(330.0, 280.0);
    assert_eq!(desk.told(source), []);
    desk.wants(offer, "text/that-nobody-offered");
    assert_eq!(desk.told(source), [None]);
    desk.wants(offer, "text/uri-list");
    assert_eq!(desk.told(source), [files()]);
    desk.server.pointer_to(10.0, 10.0);
    assert_eq!(desk.told(source), [None]);
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(targets(&heard, source), [files()]);
    assert_eq!(said(&heard, source, ACTION), [words(&[COPY])]);
    desk.lets_go();
    assert_eq!(desk.told(source), []);
}

#[test]
fn an_app_of_an_older_protocol_is_told_who_takes_it_and_no_action() {
    let mut desk = desk("carry-older");
    desk.giving = older_clip(&mut desk.from, &mut desk.server);
    let serial = desk.presses();
    let source = desk.source_for(None);
    desk.starts(source, 0, serial);
    desk.from.heard(&mut desk.server);
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.server.pointer_to(10.0, 10.0);
    let heard = desk.from.heard(&mut desk.server);
    let files = Some("text/uri-list".to_string());
    assert_eq!(targets(&heard, source), [None, files, None]);
    assert_eq!(said(&heard, source, ACTION), Vec::<Vec<u8>>::new());
}

#[test]
fn what_an_app_of_an_older_protocol_drags_can_be_dropped_as_a_copy() {
    let mut desk = desk("carry-older-drop");
    desk.giving = older_clip(&mut desk.from, &mut desk.server);
    let source = desk.drags_for(None);
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.lets_go();
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 1);
    desk.reads(offer);
    assert_eq!(desk.ended(source), [SEND]);
    desk.asks(offer, FINISH, &[]);
    assert!(desk.ended(source).is_empty());
}

#[test]
fn an_app_of_an_older_protocol_gets_a_copy_without_a_word_and_is_done_when_it_lets_the_offer_go() {
    let mut desk = desk("carry-to-older");
    let newer = desk.taking.device;
    let wire = &mut desk.to.app.easel.desk.wire;
    wire.send(newer, 2, &[]);
    desk.taking = older_clip(&mut desk.to, &mut desk.server);
    let source = desk.drags_for(Some(COPY | MOVE));
    let (offer, heard) = desk.over_the_target();
    assert_eq!(said(&heard, offer, 1), Vec::<Vec<u8>>::new());
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(said(&heard, source, ACTION), [words(&[COPY])]);
    desk.lets_go();
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 1);
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
    desk.reads(offer);
    assert_eq!(desk.ended(source), [SEND]);
    desk.asks(offer, DESTROY, &[]);
    assert_eq!(desk.ended(source), [FINISHED]);
    let source = {
        desk.server.pointer_to(500.0, 400.0);
        desk.from.heard(&mut desk.server);
        desk.drags_for(Some(MOVE))
    };
    desk.over_the_target();
    desk.lets_go();
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 0);
    assert_eq!(desk.ended(source), [CANCELLED]);
}

#[test]
fn an_app_that_finishes_before_the_drop_breaks_the_protocol_and_the_other_hears_no_finish() {
    let mut desk = desk("carry-early");
    let source = desk.drags_for(Some(MOVE));
    let (offer, _) = desk.over_the_target();
    desk.wants(offer, "text/uri-list");
    desk.does(offer, MOVE, MOVE);
    let wire = &mut desk.to.app.easel.desk.wire;
    wire.send(offer, FINISH, &[]);
    let raw = wire.read(&mut desk.server);
    assert_eq!(error(&raw).map(|(code, _)| code), Some(INVALID_FINISH));
    desk.server.key(ESCAPE, true);
    assert_eq!(desk.ended(source), [CANCELLED]);
}

#[test]
fn once_an_offer_is_finished_only_letting_it_go_is_allowed() {
    let mut accept = words(&[0]);
    accept.extend(text("text/uri-list"));
    let says = [
        (ACCEPT, accept),
        (RECEIVE, text("text/uri-list")),
        (SET_ACTIONS, words(&[COPY, COPY])),
        (FINISH, Vec::new()),
    ];
    for (opcode, body) in says {
        let mut desk = desk(&format!("carry-after-{opcode}"));
        let source = desk.drags();
        let (offer, _) = desk.over_the_target();
        desk.accepts(offer);
        desk.lets_go();
        desk.asks(offer, FINISH, &[]);
        assert_eq!(desk.ended(source), [DROP_PERFORMED, FINISHED]);
        assert_eq!(desk.breaks(offer, opcode, &body), Some(INVALID_FINISH));
        assert!(desk.ended(source).is_empty());
    }
}

#[test]
fn an_app_that_refuses_after_the_drop_cannot_say_it_is_done() {
    let mut desk = desk("carry-refused-late");
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.lets_go();
    desk.from.heard(&mut desk.server);
    desk.refuses(offer);
    assert_eq!(desk.told(source), [None]);
    assert_eq!(desk.breaks(offer, FINISH, &[]), Some(INVALID_FINISH));
    assert_eq!(desk.ended(source), [CANCELLED]);
}

#[test]
fn an_app_that_stops_listening_during_a_drag_gets_no_drop() {
    let mut desk = desk("carry-released");
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.from.heard(&mut desk.server);
    let device = desk.taking.device;
    desk.asks(device, 2, &[]);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(targets(&heard, source), [None]);
    assert_eq!(said(&heard, source, ACTION), [words(&[0])]);
    desk.accepts(offer);
    assert_eq!(desk.told(source), []);
    desk.lets_go();
    assert_eq!(desk.ended(source), [CANCELLED]);
}

#[test]
fn only_an_app_that_takes_a_kind_and_an_action_gets_the_drop() {
    let some = |desk: &mut Desk, offer: u32| desk.does(offer, COPY, COPY);
    let says: [fn(&mut Desk, u32); 4] = [
        some,
        |desk, offer| desk.wants(offer, "text/uri-list"),
        |desk, offer| {
            desk.accepts(offer);
            desk.refuses(offer);
        },
        |desk, offer| {
            desk.accepts(offer);
            desk.does(offer, MOVE, MOVE);
        },
    ];
    for (at, says) in says.into_iter().enumerate() {
        let mut desk = desk(&format!("carry-half-{at}"));
        let source = desk.drags();
        let (offer, _) = desk.over_the_target();
        says(&mut desk, offer);
        desk.lets_go();
        let heard = desk.to.heard(&mut desk.server);
        assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 0);
        assert_eq!(said(&heard, desk.taking.device, OFF).len(), 1);
        assert_eq!(desk.ended(source), [CANCELLED]);
        let mut out = desk.reads(offer);
        assert_eq!(out.read(&mut [0; 8]).unwrap(), 0);
        assert_eq!(desk.breaks(offer, FINISH, &[]), Some(INVALID_FINISH));
        assert!(desk.ended(source).is_empty());
    }
}

#[test]
fn an_app_with_no_way_to_hear_of_a_drag_takes_nothing() {
    let mut desk = desk("carry-deaf");
    let device = desk.taking.device;
    desk.to.app.easel.desk.wire.send(device, 2, &[]);
    desk.to.heard(&mut desk.server);
    let source = desk.drags();
    desk.server.pointer_to(320.0, 270.0);
    desk.lets_go();
    assert_eq!(desk.ended(source), [CANCELLED]);
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(desk.to.pointer_heard(&heard, ENTER).len(), 1);
}

#[test]
fn of_two_ears_of_one_app_only_the_one_that_takes_it_gets_the_drop() {
    let mut desk = desk("carry-ears");
    let other = clip(&mut desk.to, &mut desk.server);
    let source = desk.drags();
    let (offer, heard) = desk.over_the_target();
    assert_eq!(said(&heard, other.device, OVER).len(), 1);
    desk.accepts(offer);
    desk.lets_go();
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 1);
    assert_eq!(said(&heard, other.device, DROPPED).len(), 0);
    assert_eq!(said(&heard, other.device, OFF).len(), 1);
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
}

#[test]
fn the_app_that_drags_is_told_what_the_ear_that_would_get_the_drop_says() {
    let mut desk = desk("carry-leader");
    let other = clip(&mut desk.to, &mut desk.server);
    let source = desk.drags_for(Some(COPY | MOVE));
    let (first, heard) = desk.over_the_target();
    let second = word(&said(&heard, other.device, OVER)[0], 16);
    let files = || Some("text/uri-list".to_string());
    let hears = |desk: &mut Desk| {
        let heard = desk.from.heard(&mut desk.server);
        (targets(&heard, source), said(&heard, source, ACTION))
    };
    assert_eq!(hears(&mut desk), (vec![None], vec![]));
    desk.accepts(first);
    assert_eq!(hears(&mut desk), (vec![files()], vec![words(&[COPY])]));
    desk.refuses(second);
    assert_eq!(hears(&mut desk), (vec![], vec![]));
    desk.does(second, MOVE, MOVE);
    assert_eq!(hears(&mut desk), (vec![], vec![]));
    desk.wants(second, "text/uri-list");
    assert_eq!(hears(&mut desk), (vec![], vec![words(&[MOVE])]));
    desk.asks(second, DESTROY, &[]);
    assert_eq!(hears(&mut desk), (vec![], vec![words(&[COPY])]));
    desk.lets_go();
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 1);
    assert_eq!(said(&heard, other.device, DROPPED).len(), 0);
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
}

#[test]
fn both_apps_are_told_when_they_find_no_action_in_common() {
    let mut desk = desk("carry-no-match");
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    let heard = desk.asks(offer, SET_ACTIONS, &words(&[MOVE, MOVE]));
    assert_eq!(said(&heard, offer, 2), [words(&[0])]);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(said(&heard, source, ACTION), [words(&[0])]);
    let heard = desk.asks(offer, SET_ACTIONS, &words(&[MOVE, MOVE]));
    assert_eq!(said(&heard, offer, 2), Vec::<Vec<u8>>::new());
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(said(&heard, source, ACTION), Vec::<Vec<u8>>::new());
}

#[test]
fn what_an_app_chooses_after_the_drop_has_to_be_offered() {
    let mut desk = desk("carry-ask-wrong");
    let source = desk.drags_for(Some(COPY | ASK));
    let (offer, _) = desk.over_the_target();
    desk.wants(offer, "text/uri-list");
    desk.does(offer, COPY | MOVE | ASK, ASK);
    desk.lets_go();
    let choice = words(&[COPY | MOVE, MOVE]);
    assert_eq!(
        desk.breaks(offer, SET_ACTIONS, &choice),
        Some(INVALID_ACTION)
    );
    assert_eq!(desk.ended(source), [DROP_PERFORMED, CANCELLED]);
}

#[test]
fn an_app_that_asks_and_then_chooses_nothing_cannot_say_it_is_done() {
    let mut desk = desk("carry-ask-nothing");
    let source = desk.drags_for(Some(COPY | MOVE | ASK));
    let (offer, _) = desk.over_the_target();
    desk.wants(offer, "text/uri-list");
    desk.does(offer, COPY | MOVE | ASK, ASK);
    desk.lets_go();
    desk.does(offer, COPY | MOVE, 0);
    assert_eq!(desk.breaks(offer, FINISH, &[]), Some(INVALID_FINISH));
    assert_eq!(desk.ended(source), [DROP_PERFORMED, CANCELLED]);
}

#[test]
fn an_app_gives_its_actions_once_and_before_it_drags() {
    let says: [fn(&mut Desk) -> u32; 3] = [
        |desk| desk.source(),
        |desk| desk.drags(),
        |desk| desk.drags_for(None),
    ];
    for (at, says) in says.into_iter().enumerate() {
        let mut desk = desk(&format!("carry-mask-{at}"));
        let source = says(&mut desk);
        let wire = &mut desk.from.app.easel.desk.wire;
        wire.send(source, 2, &words(&[COPY | MOVE]));
        let raw = wire.read(&mut desk.server);
        assert_eq!(error(&raw).map(|(code, _)| code), Some(INVALID_ACTION_MASK));
    }
}

#[test]
fn when_a_drag_starts_the_app_hears_once_that_the_pointer_left_and_nothing_else() {
    let mut desk = desk("carry-starts");
    let serial = desk.presses();
    let source = desk.source();
    desk.starts(source, 0, serial);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(desk.from.pointer_heard(&heard, LEAVE).len(), 1);
    for opcode in [ENTER, MOTION, BUTTON] {
        assert_eq!(desk.from.pointer_heard(&heard, opcode).len(), 0);
    }
}

#[test]
fn an_app_of_an_older_protocol_hears_nothing_when_what_it_drags_is_not_taken() {
    let ends: [fn(&mut Desk); 3] = [
        |desk| desk.lets_go(),
        |desk| {
            desk.server.key(ESCAPE, true);
        },
        |desk| {
            let (offer, _) = desk.over_the_target();
            desk.accepts(offer);
            desk.lets_go();
            desk.asks(offer, DESTROY, &[]);
        },
    ];
    for (at, end) in ends.into_iter().enumerate() {
        let mut desk = desk(&format!("carry-older-end-{at}"));
        desk.giving = older_clip(&mut desk.from, &mut desk.server);
        let source = desk.drags_for(None);
        end(&mut desk);
        assert!(desk.ended(source).is_empty());
    }
}

#[test]
fn when_two_ears_of_one_app_take_it_the_one_that_spoke_last_gets_the_drop() {
    for last in 0..2 {
        let mut desk = desk(&format!("carry-both-{last}"));
        let other = clip(&mut desk.to, &mut desk.server);
        let source = desk.drags();
        let (first, heard) = desk.over_the_target();
        let second = word(&said(&heard, other.device, OVER)[0], 16);
        let mut ears = [(first, desk.taking.device), (second, other.device)];
        ears.rotate_left(1 - last);
        for (offer, _) in ears {
            desk.accepts(offer);
        }
        let [_, (_, latest)] = ears;
        desk.lets_go();
        let heard = desk.to.heard(&mut desk.server);
        for (_, device) in ears {
            let drops = usize::from(device == latest);
            assert_eq!(said(&heard, device, DROPPED).len(), drops);
        }
        assert_eq!(desk.ended(source), [DROP_PERFORMED]);
    }
}

#[test]
fn a_press_the_app_did_not_hear_starts_no_drag() {
    let mut desk = desk("carry-unheard");
    let pointer = desk.from.pointer;
    desk.from.app.easel.desk.wire.send(pointer, 1, &[]);
    desk.from.heard(&mut desk.server);
    let before = u32::from(SERIAL_COUNTER.next_serial());
    desk.server.button(MOUSE, LEFT, true);
    let after = u32::from(SERIAL_COUNTER.next_serial());
    for serial in before..=after {
        let source = desk.source();
        desk.starts(source, 0, serial);
        let heard = desk.from.heard(&mut desk.server);
        assert_eq!(said(&heard, source, CANCELLED).len(), 1);
        assert!(!desk.server.hands.input().is_carrying());
        desk.from.app.easel.desk.wire.send(source, 1, &[]);
    }
}

#[test]
fn what_was_dragged_once_cannot_be_dragged_again() {
    let mut desk = desk("carry-again");
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.lets_go();
    desk.server.pointer_to(500.0, 400.0);
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
    let serial = desk.presses();
    desk.starts(source, 0, serial);
    let raw = desk.from.app.easel.desk.wire.read(&mut desk.server);
    assert_eq!(error(&raw).map(|(code, _)| code), Some(USED_SOURCE));
    assert!(!desk.server.hands.input().is_carrying());
}

#[test]
fn an_app_that_asks_the_person_says_after_the_drop_what_it_did() {
    let mut desk = desk("carry-ask");
    let source = desk.drags_for(Some(COPY | MOVE | ASK));
    let (offer, _) = desk.over_the_target();
    desk.wants(offer, "text/uri-list");
    desk.does(offer, COPY | MOVE | ASK, ASK);
    desk.lets_go();
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(said(&heard, source, ACTION), [words(&[ASK])]);
    desk.does(offer, MOVE, MOVE);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(said(&heard, source, ACTION), Vec::<Vec<u8>>::new());
    desk.asks(offer, FINISH, &[]);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(said(&heard, source, ACTION), [words(&[MOVE])]);
    assert_eq!(said(&heard, source, FINISHED).len(), 1);
    desk.server.pointer_to(500.0, 400.0);
    desk.from.heard(&mut desk.server);
    let source = desk.drags_for(Some(COPY | ASK));
    let (offer, _) = desk.over_the_target();
    desk.wants(offer, "text/uri-list");
    desk.does(offer, COPY | ASK, ASK);
    desk.lets_go();
    let wire = &mut desk.to.app.easel.desk.wire;
    wire.send(offer, FINISH, &[]);
    let raw = wire.read(&mut desk.server);
    assert_eq!(error(&raw).map(|(code, _)| code), Some(INVALID_FINISH));
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(said(&heard, source, FINISHED).len(), 0);
    assert_eq!(said(&heard, source, CANCELLED).len(), 1);
}

#[test]
fn an_action_agreed_before_the_drop_stands_after_it() {
    let mut desk = desk("carry-agreed");
    let source = desk.drags_for(Some(COPY | MOVE));
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.lets_go();
    desk.from.heard(&mut desk.server);
    desk.does(offer, MOVE, MOVE);
    desk.asks(offer, FINISH, &[]);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(said(&heard, source, ACTION), Vec::<Vec<u8>>::new());
    assert_eq!(said(&heard, source, FINISHED).len(), 1);
}

#[test]
fn an_app_that_lets_the_offer_go_takes_nothing_and_after_the_drop_it_did_not_finish() {
    let mut desk = desk("carry-offer-gone");
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.asks(offer, DESTROY, &[]);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(targets(&heard, source).last(), Some(&None));
    let last = said(&heard, source, ACTION);
    assert_eq!(last.last(), Some(&words(&[0])));
    desk.lets_go();
    assert_eq!(desk.ended(source), [CANCELLED]);
    desk.server.pointer_to(500.0, 400.0);
    desk.from.heard(&mut desk.server);
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.lets_go();
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
    desk.asks(offer, DESTROY, &[]);
    assert_eq!(desk.ended(source), [CANCELLED]);
}

#[test]
fn a_preference_for_two_actions_or_for_one_that_was_not_given_breaks_the_protocol() {
    for (at, says) in [[COPY | MOVE, COPY | MOVE], [MOVE, COPY], [0, COPY]]
        .into_iter()
        .enumerate()
    {
        let mut desk = desk(&format!("carry-prefers-{at}"));
        desk.drags();
        let (offer, _) = desk.over_the_target();
        assert_eq!(
            desk.breaks(offer, SET_ACTIONS, &words(&says)),
            Some(INVALID_ACTION)
        );
    }
}

#[test]
fn a_bar_can_be_given_what_is_dragged() {
    let mut desk = desk("carry-bar");
    let mut shelf = Shelf::new(&mut desk.server, "carry-shelf");
    let (bar, _) = shelf.shows(&mut desk.server, BAR);
    let taking = clip(&mut shelf.hand, &mut desk.server);
    let source = desk.drags();
    desk.server.pointer_to(10.0, 5.0);
    let heard = shelf.hand.heard(&mut desk.server);
    let entered = said(&heard, taking.device, OVER);
    assert_eq!(word(&entered[0], 4), bar.surface);
    let mut accept = words(&[0]);
    accept.extend(text("text/uri-list"));
    let offer = word(&entered[0], 16);
    let wire = &mut shelf.hand.app.easel.desk.wire;
    wire.send(offer, 0, &accept);
    wire.send(offer, 4, &words(&[COPY, COPY]));
    shelf.hand.heard(&mut desk.server);
    desk.lets_go();
    let heard = shelf.hand.heard(&mut desk.server);
    assert_eq!(said(&heard, taking.device, DROPPED).len(), 1);
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
}

#[test]
fn a_drop_that_nobody_takes_is_cancelled() {
    let mut desk = desk("carry-nobody");
    let source = desk.drags();
    let (_, _) = desk.over_the_target();
    desk.lets_go();
    assert_eq!(desk.ended(source), [CANCELLED]);
    desk.server.pointer_to(500.0, 400.0);
    desk.from.heard(&mut desk.server);
    let source = desk.drags();
    desk.server.pointer_to(10.0, 10.0);
    desk.lets_go();
    assert_eq!(desk.ended(source), [CANCELLED]);
}

#[test]
fn what_ends_a_drag_by_force_cancels_it_and_no_app_hears_a_button() {
    let ends: [fn(&mut Desk); 4] = [
        |desk| {
            desk.server.key(ESCAPE, true);
            desk.server.key(ESCAPE, false);
        },
        |desk| desk.server.device_gone(MOUSE),
        |desk| desk.server.hands_away(),
        |desk| desk.server.pointer_away(true),
    ];
    for (at, end) in ends.into_iter().enumerate() {
        let mut desk = desk(&format!("carry-force-{at}"));
        let source = desk.drags();
        let (offer, _) = desk.over_the_target();
        desk.accepts(offer);
        end(&mut desk);
        let heard = desk.to.heard(&mut desk.server);
        assert_eq!(said(&heard, desk.taking.device, OFF).len(), 1);
        assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 0);
        assert_eq!(desk.to.pointer_heard(&heard, BUTTON).len(), 0);
        assert_eq!(desk.to.keyboard_heard(&heard, 3).len(), 0);
        assert_eq!(desk.ended(source), [CANCELLED]);
        desk.lets_go();
        let heard = desk.to.heard(&mut desk.server);
        assert_eq!(desk.to.pointer_heard(&heard, BUTTON).len(), 0);
        let heard = desk.from.heard(&mut desk.server);
        assert_eq!(desk.from.pointer_heard(&heard, BUTTON).len(), 0);
        assert_eq!(desk.from.keyboard_heard(&heard, 3).len(), 0);
    }
}

#[test]
fn a_drag_ends_when_its_app_takes_the_data_back_or_leaves() {
    let mut desk = desk("carry-back");
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.from.app.easel.desk.wire.send(source, 1, &[]);
    desk.from.heard(&mut desk.server);
    assert!(!desk.server.hands.input().is_carrying());
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(said(&heard, desk.taking.device, OFF).len(), 1);
    desk.lets_go();
    desk.server.pointer_to(500.0, 400.0);
    desk.from.heard(&mut desk.server);
    desk.drags();
    desk.over_the_target();
    drop(desk.from);
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(desk.server.clients(), 1);
    assert!(!desk.server.hands.input().is_carrying());
    assert_eq!(said(&heard, desk.taking.device, OFF).len(), 1);
}

#[test]
fn a_drag_goes_on_when_the_window_it_came_from_closes() {
    let mut desk = desk("carry-orphan");
    let source = desk.drags();
    let wire = &mut desk.from.app.easel.desk.wire;
    wire.send(desk.source_win.top, 0, &[]);
    desk.from.heard(&mut desk.server);
    assert!(desk.server.hands.input().is_carrying());
    let heard = desk.to.heard(&mut desk.server);
    let entered = said(&heard, desk.taking.device, OVER);
    desk.accepts(word(&entered[0], 16));
    desk.lets_go();
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
}

#[test]
fn a_drag_nobody_pressed_for_is_cancelled_at_once() {
    let mut desk = desk("carry-unasked");
    let serial = desk.presses();
    desk.lets_go();
    let source = desk.source();
    desk.starts(source, 0, serial);
    assert_eq!(desk.ended(source), [CANCELLED]);
    let serial = desk.presses();
    let source = desk.source();
    desk.starts(source, 0, serial + 1000);
    assert_eq!(
        said(&desk.from.heard(&mut desk.server), source, CANCELLED).len(),
        1
    );
    let taking = desk.taking.device;
    let origin = desk.target_win.surface;
    let key = {
        desk.server.key(30, true);
        let heard = desk.from.heard(&mut desk.server);
        let pressed = desk.from.keyboard_heard(&heard, 3);
        word(&pressed[0], 0)
    };
    let wire = &mut desk.to.app.easel.desk.wire;
    wire.send(taking, START_DRAG, &words(&[0, origin, 0, serial]));
    desk.to.heard(&mut desk.server);
    assert!(!desk.server.hands.input().is_carrying());
    let source = desk.source();
    desk.starts(source, 0, key);
    desk.from.heard(&mut desk.server);
    assert!(!desk.server.hands.input().is_carrying());
    desk.origin = desk.from.app.easel.surface();
    let source = desk.source();
    desk.starts(source, 0, serial);
    desk.from.heard(&mut desk.server);
    assert!(!desk.server.hands.input().is_carrying());
    desk.origin = desk.source_win.surface;
    let source = desk.source();
    desk.starts(source, 0, serial);
    desk.from.heard(&mut desk.server);
    assert!(desk.server.hands.input().is_carrying());
}

#[test]
fn a_drag_cannot_name_an_earlier_press_while_another_is_held() {
    let mut desk = desk("carry-stale");
    let first = desk.presses();
    desk.lets_go();
    let second = desk.presses();
    let source = desk.source();
    desk.starts(source, 0, first);
    desk.from.heard(&mut desk.server);
    assert!(!desk.server.hands.input().is_carrying());
    let source = desk.source();
    desk.starts(source, 0, second);
    desk.from.heard(&mut desk.server);
    assert!(desk.server.hands.input().is_carrying());
}

#[test]
fn a_second_button_during_a_drag_is_heard_by_nobody_and_drops_nothing() {
    let mut desk = desk("carry-second");
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.server.button(MOUSE, RIGHT, true);
    desk.server.button(MOUSE, RIGHT, false);
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(desk.to.pointer_heard(&heard, BUTTON).len(), 0);
    assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 0);
    assert!(desk.server.hands.input().is_carrying());
    desk.lets_go();
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
}

#[test]
fn a_drag_without_data_is_told_only_to_its_own_app() {
    let mut desk = desk("carry-own");
    let serial = desk.presses();
    desk.starts(0, 0, serial);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(desk.from.pointer_heard(&heard, LEAVE).len(), 1);
    let entered = said(&heard, desk.giving.device, OVER);
    assert_eq!(entered.len(), 1);
    assert_eq!(word(&entered[0], 16), 0);
    for (x, y) in [(320.0, 270.0), (330.0, 280.0), (340.0, 280.0)] {
        desk.server.pointer_to(x, y);
    }
    let of_the_drag = |heard: &Heard, device: u32| {
        [OVER, OFF, MOVED, DROPPED].map(|opcode| said(heard, device, opcode).len())
    };
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(of_the_drag(&heard, desk.taking.device), [0, 0, 0, 0]);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(of_the_drag(&heard, desk.giving.device), [0, 1, 0, 0]);
    desk.lets_go();
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(of_the_drag(&heard, desk.taking.device), [0, 0, 0, 0]);
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(of_the_drag(&heard, desk.giving.device), [0, 0, 0, 0]);
    desk.server.pointer_to(500.0, 400.0);
    desk.from.heard(&mut desk.server);
    let serial = desk.presses();
    desk.starts(0, 0, serial);
    desk.from.heard(&mut desk.server);
    desk.lets_go();
    let heard = desk.from.heard(&mut desk.server);
    assert_eq!(said(&heard, desk.giving.device, DROPPED).len(), 1);
    let serial = desk.presses();
    desk.starts(0, 0, serial);
    desk.from.heard(&mut desk.server);
    assert!(desk.server.hands.input().is_carrying());
    let gone = desk.source_win;
    desk.from.app.easel.desk.wire.send(gone.top, 0, &[]);
    desk.from.app.easel.desk.wire.send(gone.xdg, 0, &[]);
    desk.from.app.easel.destroy(gone.surface);
    desk.from.heard(&mut desk.server);
    assert!(!desk.server.hands.input().is_carrying());
}

#[test]
fn the_picture_of_a_drag_hears_from_the_screen_the_pointer_is_on() {
    let begun = Instant::now();
    let mut desk = desk("carry-pace");
    let serial = desk.presses();
    let source = desk.source();
    let icon = desk.from.app.easel.surface();
    let picture = desk.from.app.picture(300, 100);
    desk.starts(source, icon, serial);
    let wire = &mut desk.from.app.easel.desk.wire;
    let asked = wire.id();
    wire.send(icon, 1, &words(&[picture, 0, 0]));
    wire.send(icon, 3, &words(&[asked]));
    wire.send(icon, 6, &[]);
    let answered = |desk: &mut Desk| {
        let heard = desk.from.heard(&mut desk.server);
        heard.iter().any(|(from, _, _)| *from == asked)
    };
    assert!(!answered(&mut desk));
    desk.server.tick_beside_screens(begun);
    assert!(!answered(&mut desk));
    let on = lit(1000, 800)[0];
    desk.server.drew(Spot {
        place: PlaceId(9),
        ..on
    });
    assert!(!answered(&mut desk));
    desk.server.drew(on);
    assert!(answered(&mut desk));
}

#[test]
fn the_picture_an_app_gives_follows_the_pointer_under_the_arrow_until_the_drag_ends() {
    let mut desk = desk("carry-icon");
    let serial = desk.presses();
    let source = desk.source();
    let icon = desk.from.app.easel.surface();
    let picture = desk.from.app.picture(300, 100);
    desk.starts(source, icon, serial);
    let wire = &mut desk.from.app.easel.desk.wire;
    wire.send(icon, 1, &words(&[picture, 0, 0]));
    wire.send(icon, 6, &[]);
    desk.from.heard(&mut desk.server);
    let at = |server: &mut Server| {
        let pictures = server.pointer(CORNER, 1.0);
        assert!(pictures.last().unwrap().surface().is_none());
        pictures[..pictures.len() - 1]
            .iter()
            .map(|picture| (picture.bounds().loc.x, picture.bounds().loc.y))
            .collect::<Vec<_>>()
    };
    assert_eq!(at(&mut desk.server), [(500.0, 400.0)]);
    let wire = &mut desk.from.app.easel.desk.wire;
    wire.send(icon, 1, &words(&[picture, (-10i32) as u32, 5]));
    wire.send(icon, 6, &[]);
    desk.from.heard(&mut desk.server);
    desk.server.pointer_to(320.0, 270.0);
    assert_eq!(at(&mut desk.server), [(310.0, 275.0)]);
    let (_, _) = (desk.to.heard(&mut desk.server), desk.lets_go());
    assert_eq!(at(&mut desk.server), []);
    let serial = {
        desk.server.pointer_to(500.0, 400.0);
        desk.from.heard(&mut desk.server);
        desk.presses()
    };
    let source = desk.source();
    let window = desk.source_win.surface;
    desk.starts(source, window, serial);
    let raw = desk.from.app.easel.desk.wire.read(&mut desk.server);
    assert_eq!(error(&raw).map(|(code, _)| code), Some(0));
}

#[test]
fn the_picture_of_a_window_holds_the_pointer_that_carries_something_over_it() {
    let mut desk = desk("carry-shared");
    let serial = desk.presses();
    let source = desk.source();
    let icon = desk.from.app.easel.surface();
    let picture = desk.from.app.picture(300, 100);
    desk.starts(source, icon, serial);
    let wire = &mut desk.from.app.easel.desk.wire;
    wire.send(icon, 1, &words(&[picture, 0, 0]));
    wire.send(icon, 6, &[]);
    desk.from.heard(&mut desk.server);
    let windows = desk.server.shell.windows.stack();
    let (target, from) = (windows[0].id, windows[1].id);
    let more = |server: &mut Server, id| {
        let without = server.pictures_of(id, false, 1.0).len();
        let with = server.pictures_of(id, true, 1.0);
        let more = with.len() - without;
        assert!(more == 0 || with.last().unwrap().surface().is_none());
        more
    };
    let server = &mut desk.server;
    assert_eq!((more(server, from), more(server, target)), (1, 0));
    server.pointer_to(320.0, 270.0);
    assert_eq!((more(server, from), more(server, target)), (0, 1));
}

#[test]
fn a_lock_cancels_a_drag_and_the_lock_program_hears_nothing_of_it() {
    let mut desk = desk("carry-lock");
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    let mut locker = Locker::new(&mut desk.server, "carry-locker");
    assert_eq!(desk.ended(source), [CANCELLED]);
    desk.lets_go();
    let heard = locker.hand.heard(&mut desk.server);
    assert_eq!(locker.hand.pointer_heard(&heard, BUTTON).len(), 0);
    let source = desk.source();
    desk.starts(source, 0, 0);
    assert_eq!(desk.ended(source), [CANCELLED]);
}

#[test]
fn something_can_be_dragged_out_of_an_open_menu_onto_another_app() {
    let mut desk = desk("carry-menu");
    let serial = desk.presses();
    desk.lets_go();
    let positioner = desk.from.app.positioner((100, 100), (0, 0), true);
    let menu = desk.from.app.unsaid_menu(desk.source_win.xdg, positioner);
    grabbed(&mut desk.from, &menu, serial);
    let heard = desk.from.heard(&mut desk.server);
    drawn(&mut desk.from, &heard, &menu);
    desk.from.heard(&mut desk.server);
    desk.server.pointer_to(400.0, 350.0);
    assert_eq!(desk.server.hands.input().menus().len(), 1);
    desk.origin = menu.surface;
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    assert_eq!(desk.server.hands.input().menus().len(), 1);
    desk.lets_go();
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
}

#[test]
fn the_window_manager_hears_of_the_window_under_a_drag_only_after_the_drop() {
    let mut desk = desk("carry-hover");
    let (mut wm, seat, windows) = desk.managed();
    let source = desk.drags();
    desk.all_rounds_end(&mut wm);
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    let heard = desk.all_rounds_end(&mut wm);
    assert_eq!(of(&heard, seat, POINTER_ENTER).len(), 0);
    assert_eq!(of(&heard, seat, POINTER_MOVED).len(), 0);
    desk.server.pointer_to(500.0, 400.0);
    let heard = desk.all_rounds_end(&mut wm);
    assert_eq!(of(&heard, seat, POINTER_MOVED).len(), 0);
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.lets_go();
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
    let heard = desk.all_rounds_end(&mut wm);
    let entered = of(&heard, seat, POINTER_ENTER);
    assert_eq!(entered, [words(&[windows[0]])]);
    assert_eq!(of(&heard, seat, POINTER_MOVED).len(), 1);
}

#[test]
fn a_button_the_window_manager_binds_does_nothing_during_a_drag() {
    let mut desk = desk("carry-bound");
    let (mut wm, seat, _) = desk.managed();
    let binding = desk.binds(&mut wm, seat, GET_POINTER_BINDING, RIGHT);
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.server.button(MOUSE, RIGHT, true);
    let heard = desk.all_rounds_end(&mut wm);
    assert_eq!(of(&heard, binding, PRESSED).len(), 0);
    assert!(desk.server.hands.input().is_carrying());
    desk.lets_go();
    assert_eq!(desk.ended(source), [DROP_PERFORMED]);
    desk.server.button(MOUSE, RIGHT, false);
    desk.all_rounds_end(&mut wm);
    desk.server.button(MOUSE, RIGHT, true);
    let heard = desk.all_rounds_end(&mut wm);
    assert_eq!(of(&heard, binding, PRESSED).len(), 1);
}

#[test]
fn a_lock_cancels_a_drag_whose_drop_still_waits_for_the_window_manager() {
    let mut desk = desk("carry-lock-waiting");
    let (mut wm, seat, _) = desk.managed();
    let binding = desk.binds(&mut wm, seat, GET_KEY_BINDING, SYM_Q);
    let source = desk.drags();
    let (offer, _) = desk.over_the_target();
    desk.accepts(offer);
    desk.all_rounds_end(&mut wm);
    desk.server.key(Q, true);
    let heard = wm.heard(&mut desk.server);
    assert_eq!(of(&heard, binding, PRESSED).len(), 1);
    desk.server.pointer_to(10.0, 10.0);
    desk.lets_go();
    assert!(desk.server.hands.input().is_carrying());
    Locker::new(&mut desk.server, "carry-waiting-locker");
    let heard = desk.to.heard(&mut desk.server);
    assert_eq!(said(&heard, desk.taking.device, DROPPED).len(), 0);
    assert_eq!(said(&heard, desk.taking.device, OFF).len(), 1);
    assert_eq!(desk.ended(source), [CANCELLED]);
}

use super::hands::{BUTTON, FOCUSED, Hand, Heard, LEFT, MOUSE};
use super::lifecycle::server;
use super::locking::{Locker, locking};
use super::toplevels::lit;
use super::wire::{Wire, bind, error, globals, text, word, words};
use super::*;

const DATA_OFFER: u32 = 0;
const OFFERED: u32 = 0;
const DESTROY: u32 = 1;

pub(super) struct Board {
    door: &'static str,
    version: u32,
    set_selection: u32,
    serial: bool,
    selection: u32,
}

const CLIPBOARD: Board = Board {
    door: "wl_data_device_manager",
    version: 3,
    set_selection: 1,
    serial: true,
    selection: 5,
};

const PRIMARY: Board = Board {
    door: "zwp_primary_selection_device_manager_v1",
    version: 1,
    set_selection: 0,
    serial: true,
    selection: 1,
};

pub(super) const HELPER: Board = Board {
    door: "ext_data_control_manager_v1",
    version: 1,
    set_selection: 0,
    serial: false,
    selection: 1,
};

const HELPER_PRIMARY: Board = Board {
    set_selection: 2,
    selection: 3,
    ..HELPER
};

const OLDER_HELPER: Board = Board {
    door: "zwlr_data_control_manager_v1",
    version: 2,
    ..HELPER
};

const OLDER_HELPER_PRIMARY: Board = Board {
    door: "zwlr_data_control_manager_v1",
    version: 2,
    ..HELPER_PRIMARY
};

const HELPED: [(&Board, &Board); 4] = [
    (&HELPER, &CLIPBOARD),
    (&OLDER_HELPER, &CLIPBOARD),
    (&HELPER_PRIMARY, &PRIMARY),
    (&OLDER_HELPER_PRIMARY, &PRIMARY),
];

pub(super) struct Clip {
    pub(super) device: u32,
    pub(super) manager: u32,
    board: &'static Board,
}

pub(super) fn clip(hand: &mut Hand, server: &mut Server) -> Clip {
    clip_on(hand, server, &CLIPBOARD).0
}

pub(super) fn older_clip(hand: &mut Hand, server: &mut Server) -> Clip {
    const OLDER: Board = Board {
        version: 2,
        ..CLIPBOARD
    };
    clip_on(hand, server, &OLDER).0
}

pub(super) fn clip_on(
    hand: &mut Hand,
    server: &mut Server,
    board: &'static Board,
) -> (Clip, Heard) {
    let seat = hand.seat;
    let wire = &mut hand.app.easel.desk.wire;
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let events = wire.read(server);
    let (door, _) = globals(&events, registry)
        .into_iter()
        .find(|(_, interface)| interface == board.door)
        .unwrap();
    let manager = wire.id();
    wire.send(registry, 0, &bind(door, board.door, board.version, manager));
    let device = wire.id();
    wire.send(manager, 1, &words(&[device, seat]));
    let heard = hand.heard(server);
    (
        Clip {
            device,
            manager,
            board,
        },
        heard,
    )
}

pub(super) fn copies(hand: &mut Hand, clip: &Clip, kinds: &[&str]) -> u32 {
    let wire = &mut hand.app.easel.desk.wire;
    let source = wire.id();
    wire.send(clip.manager, 0, &words(&[source]));
    for kind in kinds {
        wire.send(source, 0, &text(kind));
    }
    let told: &[u32] = if clip.board.serial {
        &[source, 0]
    } else {
        &[source]
    };
    wire.send(clip.device, clip.board.set_selection, &words(told));
    source
}

pub(super) fn selected(heard: &Heard, clip: &Clip) -> Option<Vec<String>> {
    let offer = heard
        .iter()
        .filter(|(from, opcode, _)| *from == clip.device && *opcode == clip.board.selection)
        .map(|(_, _, body)| word(body, 0))
        .next_back()?;
    Some(
        heard
            .iter()
            .filter(|(from, opcode, _)| *from == offer && *opcode == OFFERED)
            .map(|(_, _, body)| {
                let length = usize::try_from(word(body, 0)).unwrap();
                String::from_utf8(body[4..4 + length - 1].to_vec()).unwrap()
            })
            .collect(),
    )
}

fn offered(heard: &Heard, clip: &Clip) -> usize {
    heard
        .iter()
        .filter(|(from, opcode, _)| *from == clip.device && *opcode == DATA_OFFER)
        .count()
}

pub(super) fn click(hand: &mut Hand, server: &mut Server, x: f64, y: f64) -> Heard {
    server.pointer_to(x, y);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(server);
    assert!(!hand.pointer_heard(&heard, BUTTON).is_empty());
    heard
}

#[test]
fn what_the_app_with_the_keyboard_copies_is_offered_to_the_app_that_takes_the_keyboard_next() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut reader = Hand::new(&mut server, "clip-reader");
    reader.shows(&mut server, 400, 300);
    let mut writer = Hand::new(&mut server, "clip-writer");
    writer.shows(&mut server, 300, 200);
    let reading = clip(&mut reader, &mut server);
    let writing = clip(&mut writer, &mut server);
    copies(&mut writer, &writing, &["text/plain", "text/html"]);
    writer.heard(&mut server);
    let heard = reader.heard(&mut server);
    assert_eq!(selected(&heard, &reading), None);
    let heard = click(&mut reader, &mut server, 320.0, 270.0);
    assert_eq!(
        selected(&heard, &reading),
        Some(vec!["text/plain".to_string(), "text/html".to_string()])
    );
    assert_eq!(server.said(), Vec::<String>::new());
}

#[test]
fn an_app_without_the_keyboard_cannot_set_what_others_paste() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut behind = Hand::new(&mut server, "clip-behind");
    behind.shows(&mut server, 400, 300);
    let mut front = Hand::new(&mut server, "clip-front");
    front.shows(&mut server, 300, 200);
    let hidden = clip(&mut behind, &mut server);
    let shown = clip(&mut front, &mut server);
    copies(&mut behind, &hidden, &["text/plain"]);
    behind.heard(&mut server);
    let heard = front.heard(&mut server);
    assert_eq!(selected(&heard, &shown), None);
    assert_eq!(offered(&heard, &shown), 0);
    let heard = click(&mut behind, &mut server, 320.0, 270.0);
    assert_eq!(selected(&heard, &hidden), Some(Vec::new()));
    assert_eq!(offered(&heard, &hidden), 0);
}

#[test]
fn an_app_that_names_too_many_kinds_of_data_for_one_copy_is_let_go() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "clip-kinds");
    hand.shows(&mut server, 400, 300);
    let held = clip(&mut hand, &mut server);
    let names: Vec<String> = (0..=clip::KINDS).map(|at| format!("kind/{at}")).collect();
    let kinds: Vec<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(server.clients(), 1);
    copies(
        &mut hand,
        &held,
        &kinds[..usize::try_from(clip::KINDS).unwrap()],
    );
    hand.heard(&mut server);
    assert_eq!(server.clients(), 1);
    copies(&mut hand, &held, &kinds);
    hand.heard(&mut server);
    assert_eq!(server.clients(), 0);
    let gone = server.farewells();
    assert_eq!(gone.len(), 1);
    let said = &gone[0].recorded;
    assert!(
        said.contains("more than 64 kinds of data in one copy"),
        "{said}"
    );
}

fn asks_late(board: &'static Board) {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut reader = Hand::new(&mut server, "clip-late");
    reader.shows(&mut server, 400, 300);
    let mut writer = Hand::new(&mut server, "clip-early");
    writer.shows(&mut server, 300, 200);
    let (writing, _) = clip_on(&mut writer, &mut server, board);
    copies(&mut writer, &writing, &["text/plain"]);
    writer.heard(&mut server);
    click(&mut reader, &mut server, 320.0, 270.0);
    let (reading, heard) = clip_on(&mut reader, &mut server, board);
    assert_eq!(
        selected(&heard, &reading),
        Some(vec!["text/plain".to_string()])
    );
    assert_eq!(server.said(), Vec::<String>::new());
}

#[test]
fn an_app_with_the_keyboard_that_asks_for_the_clipboard_late_is_offered_what_it_may_paste() {
    asks_late(&CLIPBOARD);
}

#[test]
fn an_app_with_the_keyboard_that_asks_for_the_primary_selection_late_is_offered_it() {
    asks_late(&PRIMARY);
}

#[test]
fn an_app_without_the_keyboard_that_asks_for_the_clipboard_late_is_offered_nothing() {
    for board in [&CLIPBOARD, &PRIMARY] {
        let mut server = server();
        server.screens(&lit(1000, 800));
        let mut behind = Hand::new(&mut server, "clip-behind-late");
        behind.shows(&mut server, 400, 300);
        let mut front = Hand::new(&mut server, "clip-front-early");
        front.shows(&mut server, 300, 200);
        let (writing, _) = clip_on(&mut front, &mut server, board);
        copies(&mut front, &writing, &["text/plain"]);
        front.heard(&mut server);
        let (reading, heard) = clip_on(&mut behind, &mut server, board);
        assert_eq!(selected(&heard, &reading), None);
        assert_eq!(offered(&heard, &reading), 0);
    }
}

const OBJECTS: usize = 4096;
const OFFER_DESTROY: u32 = 2;

fn keeps(
    hand: &mut Hand,
    server: &mut Server,
    held: &Clip,
    last: &mut Option<u32>,
    count: usize,
) -> Vec<u32> {
    let mut offers = Vec::new();
    let mut copied = 0;
    while copied < count {
        let batch = (count - copied).min(50);
        for _ in 0..batch {
            let source = copies(hand, held, &["text/plain"]);
            if let Some(old) = last.replace(source) {
                hand.app.easel.desk.wire.send(old, DESTROY, &[]);
            }
        }
        copied += batch;
        let heard = hand.heard(server);
        offers.extend(
            heard
                .iter()
                .filter(|(from, opcode, _)| *from == held.device && *opcode == DATA_OFFER)
                .map(|(_, _, body)| word(body, 0)),
        );
    }
    offers
}

#[test]
fn an_app_that_keeps_more_offers_of_its_own_copies_than_its_limit_is_let_go() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "clip-keeper");
    hand.shows(&mut server, 400, 300);
    let held = clip(&mut hand, &mut server);
    let mut last = None;
    let offers = keeps(&mut hand, &mut server, &held, &mut last, OBJECTS);
    assert_eq!(offers.len(), OBJECTS);
    assert_eq!(server.clients(), 1);
    hand.app.easel.desk.wire.send(offers[0], OFFER_DESTROY, &[]);
    keeps(&mut hand, &mut server, &held, &mut last, 1);
    assert_eq!(server.clients(), 1);
    keeps(&mut hand, &mut server, &held, &mut last, 1);
    assert_eq!(server.clients(), 0);
}

#[test]
fn an_app_that_names_a_kind_of_data_too_long_is_let_go() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "clip-long-kind");
    hand.shows(&mut server, 400, 300);
    let held = clip(&mut hand, &mut server);
    let longest = "k".repeat(clip::KIND_NAME);
    copies(&mut hand, &held, &[&longest]);
    hand.heard(&mut server);
    assert_eq!(server.clients(), 1);
    let longer = "k".repeat(clip::KIND_NAME + 1);
    copies(&mut hand, &held, &[&longer]);
    hand.heard(&mut server);
    assert_eq!(server.clients(), 0);
    let gone = server.farewells();
    assert_eq!(gone.len(), 1);
    let said = &gone[0].recorded;
    assert!(
        said.contains("named a kind of data in more than 256 bytes"),
        "{said}"
    );
}

#[test]
fn a_helper_without_a_window_reads_what_was_copied_before_and_after_it_came() {
    for (helper, board) in HELPED {
        let mut server = server();
        server.screens(&lit(1000, 800));
        let mut front = Hand::new(&mut server, "clip-helped");
        front.shows(&mut server, 400, 300);
        let (writing, _) = clip_on(&mut front, &mut server, board);
        let source = copies(&mut front, &writing, &["text/plain"]);
        front.heard(&mut server);
        let mut hand = Hand::new(&mut server, "clip-helper");
        let (reading, heard) = clip_on(&mut hand, &mut server, helper);
        assert_eq!(
            selected(&heard, &reading),
            Some(vec!["text/plain".to_string()])
        );
        let offer = heard
            .iter()
            .filter(|(from, opcode, _)| {
                *from == reading.device && *opcode == reading.board.selection
            })
            .map(|(_, _, body)| word(body, 0))
            .next_back()
            .unwrap();
        let (_, end) = UnixStream::pair().unwrap();
        hand.app
            .easel
            .desk
            .wire
            .send_file(offer, 0, &text("text/plain"), end.as_fd());
        hand.heard(&mut server);
        let asked = front.heard(&mut server);
        assert!(
            asked
                .iter()
                .any(|(from, _, body)| *from == source && *body == text("text/plain")),
            "the app that copied was not asked for it"
        );
        copies(&mut front, &writing, &["text/html"]);
        front.heard(&mut server);
        let heard = hand.heard(&mut server);
        assert_eq!(
            selected(&heard, &reading),
            Some(vec!["text/html".to_string()])
        );
        assert_eq!(server.said(), Vec::<String>::new());
    }
}

#[test]
fn what_a_helper_without_a_window_copies_is_offered_to_the_app_with_the_keyboard_alone() {
    for (helper, board) in HELPED {
        let mut server = server();
        server.screens(&lit(1000, 800));
        let mut behind = Hand::new(&mut server, "clip-not-helped");
        behind.shows(&mut server, 400, 300);
        let mut front = Hand::new(&mut server, "clip-helped-front");
        front.shows(&mut server, 300, 200);
        let (hidden, _) = clip_on(&mut behind, &mut server, board);
        let (reading, _) = clip_on(&mut front, &mut server, board);
        let mut hand = Hand::new(&mut server, "clip-helper-writes");
        let (writing, _) = clip_on(&mut hand, &mut server, helper);
        copies(&mut hand, &writing, &["text/plain"]);
        hand.heard(&mut server);
        let heard = front.heard(&mut server);
        assert_eq!(
            selected(&heard, &reading),
            Some(vec!["text/plain".to_string()])
        );
        let heard = behind.heard(&mut server);
        assert_eq!(offered(&heard, &hidden), 0);
        drop(hand);
        let mut heard = front.heard(&mut server);
        heard.extend(front.heard(&mut server));
        assert_eq!(offered(&heard, &reading), 0);
        assert_eq!(selected(&heard, &reading), Some(Vec::new()));
        assert_eq!(server.clients(), 2);
    }
}

#[test]
fn a_helper_that_names_too_many_kinds_of_data_or_one_too_long_is_let_go() {
    let many: Vec<String> = (0..=clip::KINDS).map(|at| format!("kind/{at}")).collect();
    let long = vec!["k".repeat(clip::KIND_NAME + 1)];
    for helper in [&HELPER, &OLDER_HELPER] {
        for names in [&many, &long] {
            let mut server = server();
            let mut hand = Hand::new(&mut server, "clip-helper-kinds");
            let (held, _) = clip_on(&mut hand, &mut server, helper);
            let kinds: Vec<&str> = names.iter().map(String::as_str).collect();
            copies(&mut hand, &held, &kinds[1..]);
            hand.heard(&mut server);
            assert_eq!(server.clients(), 1);
            copies(&mut hand, &held, &kinds);
            hand.heard(&mut server);
            assert_eq!(server.clients(), 0);
        }
    }
}

#[test]
fn what_a_helper_makes_counts_against_its_allowance_until_it_is_given_back() {
    for helper in [&HELPER, &OLDER_HELPER] {
        let mut server = server();
        let mut hand = Hand::new(&mut server, "clip-helper-many");
        let (held, _) = clip_on(&mut hand, &mut server, helper);
        for _ in 0..3000 {
            let wire = &mut hand.app.easel.desk.wire;
            let source = wire.id();
            wire.send(held.manager, 0, &words(&[source]));
            wire.send(source, DESTROY, &[]);
            if source.is_multiple_of(50) {
                hand.heard(&mut server);
            }
        }
        hand.heard(&mut server);
        assert_eq!(server.clients(), 1);
        for _ in 0..3000 {
            let wire = &mut hand.app.easel.desk.wire;
            let source = wire.id();
            if !wire.try_raw(&asks(held.manager, source), None) {
                break;
            }
            if source.is_multiple_of(50) {
                server.dispatch().unwrap();
            }
        }
        server.dispatch().unwrap();
        assert_eq!(server.clients(), 0);
    }
}

#[test]
fn the_lock_is_offered_no_copy_and_makes_none_and_the_app_has_its_own_after_the_opening() {
    for board in [&CLIPBOARD, &PRIMARY] {
        let mut server = locking();
        let mut app = Hand::new(&mut server, "clip-before-the-lock");
        app.shows(&mut server, 300, 200);
        let (own, _) = clip_on(&mut app, &mut server, board);
        copies(&mut app, &own, &["text/plain"]);
        app.heard(&mut server);
        let mut locker = Locker::new(&mut server, "clip-at-the-lock");
        let (early, heard) = clip_on(&mut locker.hand, &mut server, board);
        assert_eq!(offered(&heard, &early), 0);
        server.lock_shown();
        let heard = locker.comes_up(&mut server);
        assert_eq!(locker.hand.keyboard_heard(&heard, FOCUSED).len(), 1);
        assert_eq!(offered(&heard, &early), 0);
        let (late, heard) = clip_on(&mut locker.hand, &mut server, board);
        assert_eq!(offered(&heard, &late) + offered(&heard, &early), 0);
        copies(&mut locker.hand, &late, &["text/typed-at-the-lock"]);
        let heard = locker.hand.heard(&mut server);
        assert_eq!(offered(&heard, &late) + offered(&heard, &early), 0);
        app.heard(&mut server);
        locker.unlocks(&mut server);
        let heard = app.heard(&mut server);
        assert_eq!(selected(&heard, &own), Some(vec!["text/plain".to_string()]));
        assert_eq!(server.said(), Vec::<String>::new());
    }
}

#[test]
fn a_helper_takes_a_password_out_of_the_clipboard_while_the_session_is_locked() {
    for (helper, board) in HELPED {
        let mut server = locking();
        let mut app = Hand::new(&mut server, "clip-of-a-password");
        app.shows(&mut server, 300, 200);
        let (own, _) = clip_on(&mut app, &mut server, board);
        copies(&mut app, &own, &["text/password"]);
        app.heard(&mut server);
        let mut locker = Locker::new(&mut server, "clip-beside-a-helper");
        server.lock_shown();
        let (at_the_lock, _) = clip_on(&mut locker.hand, &mut server, board);
        locker.shows(&mut server);
        let mut hand = Hand::new(&mut server, "clip-helper-at-a-lock");
        let (writing, _) = clip_on(&mut hand, &mut server, helper);
        copies(&mut hand, &writing, &["text/plain"]);
        hand.heard(&mut server);
        let heard = locker.hand.heard(&mut server);
        assert_eq!(offered(&heard, &at_the_lock), 0);
        locker.unlocks(&mut server);
        let heard = app.heard(&mut server);
        assert_eq!(selected(&heard, &own), Some(vec!["text/plain".to_string()]));
    }
}

fn asks(manager: u32, source: u32) -> Vec<u8> {
    words(&[manager, 12 << 16, source])
}

#[test]
fn the_lock_program_is_not_told_that_there_is_a_clipboard_for_helpers() {
    let mut server = server();
    let (ours, theirs) = UnixStream::pair().unwrap();
    server.welcome_lock_program(ours).unwrap();
    let mut wire = Wire::over(theirs);
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let events = wire.read(&mut server);
    let found = globals(&events, registry);
    assert!(found.iter().any(|(_, name)| name == "wl_compositor"));
    assert!(
        !found
            .iter()
            .any(|(_, name)| name == HELPER.door || name == OLDER_HELPER.door)
    );
}

#[test]
fn a_helper_that_names_another_kind_of_data_after_its_copy_was_set_is_let_go() {
    for (helper, _) in HELPED {
        let mut server = server();
        let mut hand = Hand::new(&mut server, "clip-helper-late");
        let (held, _) = clip_on(&mut hand, &mut server, helper);
        let first = copies(&mut hand, &held, &["text/plain"]);
        hand.app.easel.desk.wire.send(first, DESTROY, &[]);
        let second = copies(&mut hand, &held, &["text/plain"]);
        hand.heard(&mut server);
        assert_eq!(server.clients(), 1);
        let wire = &mut hand.app.easel.desk.wire;
        wire.send(second, 0, &text("text/html"));
        let events = wire.read(&mut server);
        assert_eq!(error(&events).map(|(code, _)| code), Some(1));
        assert_eq!(server.clients(), 0);
    }
}

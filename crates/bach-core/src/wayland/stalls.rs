use std::io::IoSliceMut;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};

use rustix::io::Errno;
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, recvmsg};

use super::clipboard::{click, clip, copies};
use super::hands::Hand;
use super::lifecycle::{memory, open_as, said_goodbye, server, settles_at};
use super::toplevels::{events, lit};
use super::wire::{Desk, NARROW, answered, desk, error, hears_all, text, word, words};
use super::*;

const WAIT: Duration = Duration::from_secs(20);
const MOTION: u32 = 2;
const SEND: u32 = 1;
const RECEIVE: u32 = 1;
const SELECTION: u32 = 5;
const FILES_AT_ONCE: usize = 28;
const FILES_THAT_WAIT: usize = 256;
const A_MOTION_AND_ITS_FRAME: usize = 28;
const MOTIONS_AT_ONCE: usize = 10;
const IN_THE_KERNEL: usize = 4096;
const PLACES: usize = 50;
const AN_ANSWER: usize = 12;

type Heard = Vec<(u32, u32, Vec<u8>)>;

fn two(server: &mut Server) -> (Hand, Hand) {
    NARROW.set(Some(IN_THE_KERNEL));
    server.screens(&lit(1000, 800));
    let mut below = Hand::new(server, "stall-below");
    below.shows(server, 400, 300);
    let mut above = Hand::new(server, "stall-above");
    above.shows(server, 300, 200);
    server.pointer_to(500.0, 400.0);
    drains(&mut above, server);
    NARROW.set(None);
    (below, above)
}

fn moves(server: &mut Server, step: usize) -> usize {
    server.pointer_to(500.0 + (step % PLACES) as f64, 400.0);
    let apps = server.clients();
    if apps == 2 && step.is_multiple_of(MOTIONS_AT_ONCE) {
        hears_all(server);
        server.flush().unwrap();
    }
    apps
}

enum Read {
    Bytes(Vec<u8>),
    Nothing,
    Ended,
}

fn reads(hand: &Hand, files: &mut Vec<OwnedFd>) -> Read {
    let mut bytes = vec![0; 1024 * 1024];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(FILES_AT_ONCE))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let socket = &hand.app.easel.desk.wire.socket;
    let flags = RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC;
    let got = recvmsg(
        socket.as_fd(),
        &mut [IoSliceMut::new(&mut bytes)],
        &mut ancillary,
        flags,
    );
    match got {
        Ok(got) => {
            assert!(!got.flags.contains(ReturnFlags::CTRUNC));
            for message in ancillary.drain() {
                if let RecvAncillaryMessage::ScmRights(sent) = message {
                    files.extend(sent);
                }
            }
            if got.bytes == 0 {
                return Read::Ended;
            }
            bytes.truncate(got.bytes);
            Read::Bytes(bytes)
        }
        Err(Errno::AGAIN) => Read::Nothing,
        Err(Errno::CONNRESET) => Read::Ended,
        Err(error) => panic!("cannot read: {error}"),
    }
}

fn hears(
    hand: &mut Hand,
    server: &mut Server,
    done: impl Fn(&[u8], usize) -> bool,
) -> (Heard, Vec<OwnedFd>) {
    let until = Instant::now() + WAIT;
    let (mut heard, mut files) = (Vec::new(), Vec::new());
    while !done(&heard, files.len()) {
        match reads(hand, &mut files) {
            Read::Bytes(bytes) => heard.extend(bytes),
            Read::Nothing => std::thread::sleep(Duration::from_millis(1)),
            Read::Ended => panic!("let go after {} bytes", heard.len()),
        }
        let so_far = (heard.len(), files.len());
        assert!(Instant::now() < until, "only {so_far:?} came");
        server.flush().unwrap();
    }
    (events(&heard), files)
}

fn drains(hand: &mut Hand, server: &mut Server) {
    assert!(answered(&mut hand.app.easel.desk.wire, server));
    assert!(matches!(reads(hand, &mut Vec::new()), Read::Nothing));
}

fn ends(hand: &Hand) {
    let until = Instant::now() + WAIT;
    while !matches!(reads(hand, &mut Vec::new()), Read::Ended) {
        assert!(Instant::now() < until, "the connection is still open");
    }
}

#[test]
fn an_app_that_stands_still_while_the_pointer_moves_over_it_hears_all_of_it_later() {
    let mut server = server();
    let (mut other, mut stalled) = two(&mut server);
    let motions = 200 * PLACES;
    for step in 1..=motions {
        assert_eq!(moves(&mut server, step), 2);
    }
    assert!(answered(&mut other.app.easel.desk.wire, &mut server));
    let wanted = motions * A_MOTION_AND_ITS_FRAME;
    let (heard, _) = hears(&mut stalled, &mut server, |heard, _| heard.len() >= wanted);
    let places: Vec<u32> = stalled
        .pointer_heard(&heard, MOTION)
        .iter()
        .map(|body| word(body, 4))
        .collect();
    let from = places[PLACES - 1];
    let moved: Vec<u32> = (1..=motions)
        .map(|step| from + 256 * (step % PLACES) as u32)
        .collect();
    assert_eq!(places, moved);
    assert!(answered(&mut stalled.app.easel.desk.wire, &mut server));
    assert_eq!(server.said(), Vec::<String>::new());
}

#[test]
fn an_app_that_never_reads_is_let_go_alone_and_at_once_when_too_much_waits_for_it() {
    let mut server = server();
    let (mut other, stalled) = two(&mut server);
    let fewest = UNREAD / A_MOTION_AND_ITS_FRAME;
    let most = fewest + 4 * IN_THE_KERNEL / A_MOTION_AND_ITS_FRAME + MOTIONS_AT_ONCE;
    let told = (1..=most)
        .find(|step| moves(&mut server, *step) < 2)
        .unwrap();
    assert!(told > fewest, "{told}");
    server.flush().unwrap();
    ends(&stalled);
    said_goodbye(&mut server, "it did not read what it was told");
    assert_eq!(server.shell.windows.drawn().len(), 1);
    assert_eq!(server.clients(), 1);
    assert!(answered(&mut other.app.easel.desk.wire, &mut server));
}

fn deaf(server: &mut Server) -> (Desk, u32) {
    NARROW.set(Some(IN_THE_KERNEL));
    let mut app = desk(server);
    NARROW.set(None);
    let surface = app.wire.id();
    app.wire.send(app.compositor, 0, &words(&[surface]));
    hears_all(server);
    (app, surface)
}

fn asks_for_an_answer(app: &mut Desk, server: &mut Server) {
    let answer = app.wire.id();
    app.wire.send(1, 0, &words(&[answer]));
    server.dispatch().unwrap();
}

#[test]
fn an_app_to_which_even_the_reason_cannot_be_sent_is_written_down_with_it() {
    let mut server = server();
    let (mut first, _) = deaf(&mut server);
    let too_many = (1..=2 * UNREAD / AN_ANSWER)
        .find(|_| {
            asks_for_an_answer(&mut first, &mut server);
            server.clients() == 0
        })
        .unwrap();
    said_goodbye(&mut server, "it did not read what it was told");
    let (mut app, surface) = deaf(&mut server);
    for _ in 1..too_many {
        asks_for_an_answer(&mut app, &mut server);
    }
    assert_eq!(server.clients(), 1);
    for _ in 0..=UNCOMMITTED {
        let frame = app.wire.id();
        app.wire.send(surface, 3, &words(&[frame]));
    }
    hears_all(&mut server);
    assert_eq!(server.clients(), 0);
    said_goodbye(&mut server, "it asked for more than 64 frames");
    let (heard, closed) = app.wire.ended();
    assert!(closed);
    assert_eq!(error(&heard), None);
}

#[test]
fn many_files_at_once_reach_an_app_that_reads_and_only_so_many_wait_for_one_that_does_not() {
    let name = format!("bach-paste-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let (mut reader, mut stalled) = two(&mut server);
    let reading = clip(&mut reader, &mut server);
    let writing = clip(&mut stalled, &mut server);
    click(&mut stalled, &mut server, 500.0, 400.0);
    let source = copies(&mut stalled, &writing, &["text/plain"]);
    drains(&mut stalled, &mut server);
    let heard = click(&mut reader, &mut server, 320.0, 270.0);
    let offer = heard
        .iter()
        .find(|(from, opcode, _)| *from == reading.device && *opcode == SELECTION)
        .map(|(_, _, body)| word(body, 0))
        .unwrap();
    drains(&mut stalled, &mut server);
    let mut pastes = |server: &mut Server| {
        let wire = &mut reader.app.easel.desk.wire;
        wire.send_file(offer, RECEIVE, &text("text/plain"), file.as_fd());
        hears_all(server);
    };
    let at_once = FILES_THAT_WAIT + 50;
    for _ in 0..at_once {
        pastes(&mut server);
    }
    let bytes = at_once * (8 + text("text/plain").len());
    let (heard, files) = hears(&mut stalled, &mut server, |heard, files| {
        heard.len() >= bytes && files >= at_once
    });
    let sent = heard
        .iter()
        .filter(|(from, opcode, _)| (*from, *opcode) == (source, SEND));
    assert_eq!((sent.count(), files.len()), (at_once, at_once));
    let ours = rustix::fs::fstat(&file).unwrap().st_ino;
    assert!(
        files
            .iter()
            .all(|file| rustix::fs::fstat(file).unwrap().st_ino == ours)
    );
    drop(files);
    drains(&mut stalled, &mut server);
    settles_at(
        &name,
        (1, 0),
        "after an app that reads got many files at once",
    );
    let mut most = 0;
    let stalls = (1..=2 * FILES_THAT_WAIT).find(|_| {
        pastes(&mut server);
        most = most.max(open_as(&name) - 1);
        let stays = server.clients() == 2;
        server.flush().unwrap();
        !stays
    });
    assert!(stalls.is_some_and(|pastes| pastes > FILES_THAT_WAIT));
    assert_eq!(most, FILES_THAT_WAIT);
    ends(&stalled);
    said_goodbye(&mut server, "too many files waited for it");
    settles_at(&name, (1, 0), "after the app was let go");
    assert_eq!(server.clients(), 1);
    assert!(answered(&mut reader.app.easel.desk.wire, &mut server));
}

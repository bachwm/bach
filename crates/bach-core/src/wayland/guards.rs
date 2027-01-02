use std::io::{IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;

use bach_config::Lock;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
};

use super::lives::Fake;
use super::lockers::{Bench, EMERGENCY, ENTER, block};
use super::locking::{FINISHED, LOCKED, Locker, keys_heard, locking};
use crate::control::{self, LockProgram, LockState, Prepared, WayBack};
use crate::starter::{Ending, GUARD, HandedAs, Heard, Own};

pub(super) struct End(pub(super) OwnedFd);

impl End {
    pub(super) fn says(&self, text: impl AsRef<[u8]>) {
        self.tries_to_say(text).unwrap();
    }

    pub(super) fn tries_to_say(&self, text: impl AsRef<[u8]>) -> rustix::io::Result<usize> {
        let mut none = SendAncillaryBuffer::default();
        let bytes = [IoSlice::new(text.as_ref())];
        sendmsg(&self.0, &bytes, &mut none, SendFlags::NOSIGNAL)
    }

    pub(super) fn hands(&self, text: &str, files: &[&dyn AsFd]) {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
        let mut with = SendAncillaryBuffer::new(&mut space);
        let files: Vec<_> = files.iter().map(|file| file.as_fd()).collect();
        assert!(with.push(SendAncillaryMessage::ScmRights(&files)));
        let bytes = [IoSlice::new(text.as_bytes())];
        sendmsg(&self.0, &bytes, &mut with, SendFlags::NOSIGNAL).unwrap();
    }

    pub(super) fn hears(&self) -> Option<(String, Vec<OwnedFd>)> {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(4))];
        let mut with = RecvAncillaryBuffer::new(&mut space);
        let mut bytes = [0; 2048];
        let flags = RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC;
        let got = recvmsg(
            &self.0,
            &mut [IoSliceMut::new(&mut bytes)],
            &mut with,
            flags,
        )
        .ok()?;
        let handles = with
            .drain()
            .flat_map(|message| match message {
                RecvAncillaryMessage::ScmRights(handles) => handles.collect(),
                _ => Vec::new(),
            })
            .collect();
        let text = String::from_utf8(bytes[..got.bytes].to_vec()).unwrap();
        Some((text, handles))
    }

    pub(super) fn is_closed(&self) -> bool {
        let mut line = [PollFd::new(&self.0, PollFlags::empty())];
        let within = Timespec {
            tv_sec: 5,
            tv_nsec: 0,
        };
        poll(&mut line, Some(&within)).unwrap();
        line[0].revents().contains(PollFlags::HUP)
    }

    pub(super) fn told(&self) -> Vec<String> {
        let mut told = Vec::new();
        while let Some((text, _)) = self.hears() {
            if text.is_empty() {
                told.push("(closed)".to_string());
                break;
            }
            told.push(text);
        }
        told
    }
}

pub(super) fn guarded(restarts: Option<u64>) -> Lock {
    block("my-lock", restarts)
}

pub(super) fn own(restarts: Option<u64>) -> Lock {
    Lock {
        program: None,
        ..guarded(restarts)
    }
}

pub(super) fn checks() -> Option<Prepared> {
    Some(Prepared::Fits(Vec::new()))
}

pub(super) fn line(bench: &Bench, index: usize) -> End {
    line_of(&bench.fake, index)
}

pub(super) fn line_of(fake: &Fake, index: usize) -> End {
    let mut seen = fake.0.borrow_mut();
    let (_, line) = seen.started[index].handed.take().unwrap();
    End(line.into())
}

pub(super) fn program(bench: &Bench, index: usize) -> String {
    bench.fake.0.borrow().started[index].program.clone()
}

pub(super) fn is_own(bench: &Bench, index: usize) -> bool {
    bench.fake.0.borrow().started[index].own == Some(Own::Lock)
}

pub(super) fn prepares(bench: &mut Bench, index: usize, ms: u64) {
    let talk = line(bench, index);
    talk.says("guarded 1");
    bench.follow(ms);
    assert_eq!(talk.told(), ["prepare"]);
    talk.says("ready");
    bench.follow(ms);
    assert!(talk.is_closed());
    assert_eq!(talk.told(), ["(closed)"]);
}

pub(super) struct Pair {
    pub(super) guard: End,
    pub(super) talk: End,
    pub(super) locker: Locker,
    to_guard: End,
    from_program: End,
}

pub(super) fn guard(bench: &mut Bench, index: usize, ms: u64) -> End {
    assert_eq!(program(bench, index), GUARD);
    let guard = line(bench, index);
    guard.says("here");
    bench.follow(ms);
    guard
}

pub(super) fn joins(bench: &mut Bench, guard: End, index: usize, ms: u64) -> Pair {
    let mut pair = comes(bench, guard, index, ms);
    bench.server.lock_shown();
    assert_eq!(pair.locker.told(&mut bench.server), [LOCKED]);
    pair.locker.shows(&mut bench.server);
    assert_eq!(bench.state(ms), LockState::Held);
    pair
}

pub(super) fn comes(bench: &mut Bench, guard: End, index: usize, ms: u64) -> Pair {
    let talk = line(bench, index);
    talk.says("guarded 1");
    bench.follow(ms);
    let (said, handles) = talk.hears().unwrap();
    let number = said.strip_prefix("lock ").unwrap().to_string();
    let [wayland, to_guard]: [OwnedFd; 2] = handles.try_into().unwrap();
    let (said, handles) = guard.hears().unwrap();
    assert_eq!(said, format!("program {number}"));
    let [from_program]: [OwnedFd; 1] = handles.try_into().unwrap();
    let locker = Locker::over(
        &mut bench.server,
        UnixStream::from(wayland),
        "lockers-guarded",
    );
    bench.follow(ms);
    Pair {
        guard,
        talk,
        locker,
        to_guard: End(to_guard),
        from_program: End(from_program),
    }
}

pub(super) fn locked(bench: &mut Bench) -> Pair {
    bench.asks(0).unwrap();
    let guard = guard(bench, 0, 10);
    assert_eq!(guard.told(), ["lock 1 0"]);
    joins(bench, guard, 1, 10)
}

#[test]
fn the_guard_opens_what_a_guarded_program_shows_and_the_program_hears_that_it_is_over() {
    let mut bench = Bench::new(Some(guarded(None)));
    let mut pair = locked(&mut bench);
    {
        let seen = bench.fake.0.borrow();
        let [guard, program] = &seen.started[..] else {
            panic!("started {}", seen.started.len());
        };
        assert!(guard.bound && guard.env.is_empty());
        assert_eq!(program.program, "my-lock");
        assert_eq!(
            program.env,
            [("BACH_LOCK_CONTRACT".to_string(), "guarded 1".to_string())]
        );
        assert_eq!(
            program.without,
            [
                "WAYLAND_DISPLAY",
                "WAYLAND_SOCKET",
                "DISPLAY",
                "WAYLAND_DEBUG",
                "GREETD_SOCK",
                "BACH_LOGIN_STAGE"
            ]
        );
    }
    pair.to_guard.says("empty 0");
    assert_eq!(pair.from_program.told(), ["empty 0"]);
    pair.from_program.says("ask");
    assert_eq!(pair.to_guard.told(), ["ask"]);
    assert_eq!(keys_heard(&mut pair.locker.hand, &mut bench.server), 2);
    assert!(!bench.app_hears_keys());
    pair.guard.says("yes password 1 0");
    bench.follow(20);
    assert!(!bench.server.locked());
    assert!(bench.app_hears_keys());
    assert_eq!(pair.locker.told(&mut bench.server), [FINISHED]);
    assert_eq!(pair.guard.told(), ["(closed)"]);
    assert_eq!(bench.ended(), [1]);
    assert_eq!(bench.says("the guard opened the session"), 1);
    pair.locker.unlocks(&mut bench.server);
    bench.follow(30);
    assert!(!bench.server.locked());
    assert!(bench.app_hears_keys());
    bench.tick(2_020);
    assert_eq!(bench.ended(), [1, 2]);
    assert_eq!(pair.talk.told(), ["(closed)"]);
    assert_eq!(bench.state(2_020), LockState::Ready);
}

#[test]
fn a_program_hears_that_a_monitor_is_not_covered_also_when_it_starts_later() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.asks(0).unwrap();
    bench.life.a_monitor_is_uncovered(true);
    let guard = guard(&mut bench, 0, 10);
    assert_eq!(guard.told(), ["lock 1 0"]);
    let pair = joins(&mut bench, guard, 1, 10);
    assert_eq!(pair.talk.told(), ["uncovered 1"]);
    bench.life.a_monitor_is_uncovered(false);
    assert_eq!(pair.talk.told(), ["uncovered 0"]);
}

#[test]
fn the_guard_is_that_of_the_lock_and_the_program_finds_its_line_in_its_environment() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.asks(0).unwrap();
    let seen = bench.fake.0.borrow();
    let handed = |index: usize| seen.started[index].handed.as_ref().unwrap().0.clone();
    assert_eq!(handed(0), HandedAs::Argument("--lock".to_string()));
    assert_eq!(handed(1), HandedAs::Variable("BACH_LOCK_LINE".to_string()));
}

#[test]
fn a_program_that_is_faster_than_the_guard_waits_for_it_without_a_loss() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.asks(0).unwrap();
    let talk = line(&bench, 1);
    talk.says("guarded 1");
    bench.follow(5);
    let (said, handles) = talk.hears().unwrap();
    assert_eq!((said.as_str(), handles.len()), ("lock 1", 2));
    let guard = guard(&mut bench, 0, 10);
    let (first, _) = guard.hears().unwrap();
    let (second, handles) = guard.hears().unwrap();
    assert_eq!((first.as_str(), second.as_str()), ("lock 1 0", "program 1"));
    assert_eq!(handles.len(), 1);
}

#[test]
fn a_program_that_ends_before_the_guard_is_there_is_never_told_to_it() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.asks(0).unwrap();
    let talk = line(&bench, 1);
    talk.says("guarded 1");
    bench.follow(5);
    assert_eq!(talk.told(), ["lock 1"]);
    let how = Ending::Code(1);
    bench.told(Heard::Ended { id: 2, how }, 10);
    bench.follow(20);
    assert_eq!(bench.started(), 3);
    let guard = guard(&mut bench, 0, 30);
    assert_eq!(guard.told(), ["lock 1 0"]);
    joins(&mut bench, guard, 2, 40);
}

#[test]
fn only_a_yes_of_this_lock_and_this_sleep_opens_and_anything_else_is_worth_nothing() {
    for yes in ["yes password 0 0", "yes password 2 0", "yes password 1 1"] {
        let mut bench = Bench::new(Some(guarded(None)));
        let pair = locked(&mut bench);
        pair.guard.says(yes);
        bench.follow(20);
        assert!(bench.server.locked(), "{yes}");
        assert_eq!(bench.state(20), LockState::Held, "{yes}");
        assert_eq!(bench.says("the password was right, but"), 1, "{yes}");
        pair.guard.says("yes password 1 0");
        bench.follow(30);
        assert!(!bench.server.locked(), "{yes}");
    }
}

#[test]
fn a_guard_that_says_what_is_no_word_of_its_own_is_replaced_and_opens_nothing() {
    for words in [
        &b"yes"[..],
        b"yes password",
        b"yes password 1",
        b"yes password 1 0 ",
        b"yes password 1 0 0",
        b"yes password +1 0",
        b"yes password 1  0",
        b"yes password 01 0",
        b"yes password 1 0\n",
        b"yes password 1 0\0",
        b"yes finger 1 0",
        b"started",
        b"slept 1",
        b"unable why",
        b"failed why",
        b"Yes password 1 0",
        b" yes password 1 0",
        b"yes password 1 18446744073709551616",
        b"here",
        b"here ",
        b"open",
        b"well ",
        b"well now",
        b"note",
        b"note ",
        b"note 1 2 waiting\n",
        b"note 1 2 waiting ",
        b"note 1 2 Waiting",
        b"note 1  2 waiting",
        b"note 1 02 waiting",
        b"note 1 2",
        b"note 1 waiting",
        b"note -1 2 waiting",
        b"note 3 invalid waiting",
        b"note 4294967296 2 waiting",
        b"note 1 18446744073709551616 waiting",
        b"note 1 2 waiting checking",
        b"note \xff",
        b"broken",
        b"broken one why",
        b"broken 7",
        b"broken 7 ",
        b"broken 7   ",
        b"broken 7 why\n",
        &[b'a'; 1_025],
        b"",
    ] {
        let mut bench = Bench::new(Some(guarded(None)));
        let pair = locked(&mut bench);
        pair.guard.says("note 2 700 checking");
        pair.guard.says(words);
        pair.guard.says("yes password 1 0");
        bench.follow(20);
        let shown = String::from_utf8_lossy(words);
        assert!(bench.server.locked(), "{shown}");
        assert_eq!(bench.says(": the session stays locked"), 1, "{shown}");
        assert_eq!(bench.ended(), [1, 2], "{shown}");
        bench.tick(1_020);
        assert!(bench.server.locked(), "{shown}");
        assert_eq!(program(&bench, 3), "my-lock", "{shown}");
        let next = guard(&mut bench, 2, 1_030);
        assert_eq!(next.told(), ["lock 1 0 2 700 checking"], "{shown}");
    }
}

#[test]
fn a_guard_says_first_that_it_is_there_or_opens_nothing() {
    for first in ["yes password 1 0", "here ", "well"] {
        let mut bench = Bench::new(Some(guarded(None)));
        bench.asks(0).unwrap();
        let guard = line(&bench, 0);
        guard.says(first);
        bench.follow(10);
        assert!(bench.server.locked(), "{first}");
        assert_eq!(guard.told(), ["(closed)"], "{first}");
        assert_eq!(bench.says("wrong form"), 1, "{first}");
    }
}

#[test]
fn a_guarded_program_that_unlocks_by_itself_opens_nothing_and_counts_as_crashed() {
    let mut bench = Bench::new(Some(guarded(None)));
    let mut pair = locked(&mut bench);
    pair.locker.unlocks(&mut bench.server);
    bench.follow(20);
    bench.tick(3_000);
    assert!(bench.server.locked());
    assert!(!bench.app_hears_keys());
    assert_eq!(bench.says("which only the guard can do"), 1);
    assert_eq!(bench.ended(), [2]);
    assert_eq!(program(&bench, 2), "my-lock");
    assert_eq!(bench.stands(3_000).left, 4);
    let next = joins(&mut bench, pair.guard, 2, 3_010);
    next.guard.says("yes password 1 0");
    bench.follow(3_020);
    assert!(!bench.server.locked());
}

#[test]
fn a_yes_waits_until_no_key_is_down_and_is_looked_at_again_then() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    bench.server.key(ENTER, true);
    pair.guard.says("yes password 1 0");
    bench.follow(20);
    assert!(bench.server.locked());
    bench.server.key(ENTER, false);
    bench.follow(30);
    assert!(!bench.server.locked());

    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    bench.server.key(ENTER, true);
    pair.guard.says("yes password 1 0");
    bench.follow(20);
    bench.life.display_away(true);
    bench.server.key(ENTER, false);
    bench.follow(30);
    bench.life.display_away(false);
    bench.follow(40);
    bench.tick(3_000);
    assert!(bench.server.locked());
    assert_eq!(bench.state(3_000), LockState::Held);
}

#[test]
fn a_yes_while_another_console_is_shown_opens_nothing_now_or_later() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    bench.life.display_away(true);
    pair.guard.says("yes password 1 0");
    bench.follow(20);
    assert_eq!(bench.says("the password was right, but"), 1);
    bench.life.display_away(false);
    bench.follow(30);
    bench.tick(3_000);
    assert!(bench.server.locked());
}

#[test]
fn the_count_of_wrong_passwords_goes_from_guard_to_guard_until_the_session_opens() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    pair.guard.says("note 1 4000 waiting");
    bench.follow(20);
    pair.guard.says("note 2 9000 checking");
    drop(pair.guard);
    bench.follow(30);
    assert!(bench.server.locked());
    assert_eq!(bench.says("closed its line"), 1);
    assert_eq!(bench.ended(), [1, 2]);
    assert_eq!(bench.stands(30).left, 4);
    let next = guard(&mut bench, 2, 40);
    assert_eq!(next.told(), ["lock 1 0 2 9000 checking"]);
    let mut pair = joins(&mut bench, next, 3, 50);
    pair.guard.says("note 3 12000 waiting");
    assert!(bench.takes(60).starts_with(control::LOCK_TAKEN));
    assert!(pair.locker.told(&mut bench.server).contains(&FINISHED));
    let next = guard(&mut bench, 4, 70);
    assert_eq!(next.told(), ["lock 1 0 3 12000 waiting"]);
    let pair = joins(&mut bench, next, 5, 80);
    pair.guard.says("note 0 0 waiting");
    pair.guard.says("yes password 1 0");
    bench.follow(90);
    assert!(!bench.server.locked());
    bench.tick(3_000);
    bench.asks(3_010).unwrap();
    let next = guard(&mut bench, 6, 3_020);
    assert_eq!(next.told(), ["lock 2 0"]);
}

#[test]
fn a_guard_that_ends_after_its_last_note_is_heard_to_the_end() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    pair.guard.says("note 7 9000 checking");
    drop(pair.guard);
    let how = Ending::Signal(9);
    bench.told(Heard::Ended { id: 1, how }, 20);
    assert_eq!(
        bench.says("how the guard of the lock ended: it was ended by signal 9"),
        1
    );
    let next = guard(&mut bench, 2, 30);
    assert_eq!(next.told(), ["lock 1 0 7 9000 checking"]);
}

#[test]
fn the_count_of_a_guard_that_is_ended_for_its_words_is_still_taken() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    pair.guard.says("nonsense");
    pair.guard.says("note 5 9000 checking");
    bench.follow(20);
    assert_eq!(bench.ended(), [1, 2]);
    let next = guard(&mut bench, 2, 30);
    assert_eq!(next.told(), ["lock 1 0 5 9000 checking"]);
}

#[test]
fn the_yes_of_a_guard_that_died_right_after_it_still_counts() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    pair.guard.says("yes password 1 0");
    drop(pair.guard);
    bench.follow(20);
    assert!(!bench.server.locked());
}

#[test]
fn a_note_that_waits_behind_the_yes_is_gone_with_the_opening() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    pair.guard.says("note 3 9000 checking");
    pair.guard.says("yes password 1 0");
    pair.guard.says("note 4 12000 checking");
    bench.follow(20);
    assert!(!bench.server.locked());
    bench.tick(3_000);
    bench.asks(3_010).unwrap();
    let next = guard(&mut bench, 2, 3_020);
    assert_eq!(next.told(), ["lock 2 0"]);
}

#[test]
fn a_program_of_another_contract_is_told_which_one_bach_speaks_and_the_status_names_both() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.asks(0).unwrap();
    let talk = line(&bench, 1);
    talk.says("guarded 2");
    bench.follow(10);
    assert_eq!(talk.told(), ["refused guarded 1", "(closed)"]);
    assert!(bench.server.locked());
    assert_eq!(bench.ended(), [2]);
    let misfit = "speaks `guarded 2`, and Bach speaks `guarded 1`";
    let named = LockProgram::Named("my-lock --quick".to_string());
    assert_eq!(bench.stands(10).misfits, [(named, misfit.to_string())]);
    assert_eq!(bench.says(misfit), 1);
    assert_eq!(bench.notes("guarded 2"), 0);
    assert_eq!(bench.notes("does not fit its contract"), 1);
}

#[test]
fn a_program_that_never_names_its_contract_is_ended_two_seconds_after_it_ran() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.asks(0).unwrap();
    let _guard = guard(&mut bench, 0, 10);
    let _talk = line(&bench, 1);
    bench.told(Heard::Started { id: 2, pid: 9 }, 1_000);
    assert_eq!(bench.life.due(), Some(bench.later(3_000)));
    bench.tick(2_999);
    assert!(bench.ended().is_empty());
    bench.tick(3_000);
    assert_eq!(bench.ended(), [2]);
    let misfits = bench.stands(3_000).misfits;
    assert!(misfits[0].1.contains("within 2 s"), "{misfits:?}");
}

#[test]
fn a_program_that_breaks_the_form_is_ended_and_the_guard_goes_on() {
    let many: Vec<&[u8]> = vec![b"well"; 101];
    let long = [b'a'; 1_025];
    for (words, how) in [
        (vec![&b"well "[..]], "a word that Bach does not know"),
        (vec![b"guarded 1"], "a word that Bach does not know"),
        (vec![b"password hunter2"], "a word that Bach does not know"),
        (vec![b"yes password 1 0"], "a word that Bach does not know"),
        (vec![b"power sleep"], "a word that Bach does not know"),
        (vec![b"power restart"], "a word that Bach does not know"),
        (vec![b"power off"], "a word that Bach does not know"),
        (vec![b"well\xff"], "too long or no text"),
        (vec![&long], "too long or no text"),
        (vec![b""], "closed its line to Bach"),
        (many, "more than 100 messages in a second"),
    ] {
        let mut bench = Bench::new(Some(guarded(None)));
        let pair = locked(&mut bench);
        for word in words {
            pair.talk.says(word);
        }
        bench.follow(500);
        assert_eq!(bench.says(how), 1, "{how}");
        assert_eq!(bench.says("hunter2"), 0);
        assert!(bench.server.locked());
        assert_eq!(bench.ended(), [2], "{how}");
        assert_eq!(program(&bench, 2), "my-lock");
        let next = joins(&mut bench, pair.guard, 2, 510);
        next.guard.says("yes password 1 0");
        bench.follow(520);
        assert!(!bench.server.locked());
    }
}

#[test]
fn whoever_is_silent_for_fifteen_seconds_is_replaced_and_what_waits_is_read_first() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    pair.guard.says("well");
    pair.talk.says("well");
    bench.follow(10_000);
    bench.tick(24_999);
    assert!(bench.ended().is_empty());
    pair.guard.says("well");
    pair.talk.says("well");
    bench.tick(40_000);
    assert!(bench.ended().is_empty());
    pair.guard.says("well");
    bench.tick(54_999);
    assert!(bench.ended().is_empty());
    bench.tick(55_000);
    assert_eq!(bench.ended(), [2]);
    assert_eq!(bench.says("the lock program was silent for 15 s"), 1);
    bench.tick(69_999);
    assert_eq!(bench.says("the guard of the lock was silent"), 1);
    assert!(bench.server.locked());
}

#[test]
fn the_emergency_key_ends_the_program_and_never_the_guard() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    bench.presses(&EMERGENCY);
    bench.follow(20);
    assert_eq!(bench.ended(), [2]);
    assert!(pair.guard.told().is_empty());
    let next = joins(&mut bench, pair.guard, 2, 30);
    assert_eq!(bench.stands(30).left, 4);
    assert_eq!(next.from_program.told(), Vec::<String>::new());
}

#[test]
fn a_program_that_broke_the_contract_with_the_guard_is_ended_and_an_older_one_is_not_blamed() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    pair.guard.says("broken 7 it said something else");
    bench.follow(20);
    assert_eq!(bench.state(20), LockState::Held);
    pair.guard.says("broken 1 it said something else");
    bench.follow(30);
    assert_eq!(bench.ended(), [2]);
    assert_eq!(bench.says("(it said something else)"), 1);
    assert!(bench.server.locked());
}

#[test]
fn a_guard_that_cannot_start_costs_restarts_and_leaves_the_session_locked() {
    let mut bench = Bench::new(Some(guarded(Some(1))));
    bench.asks(0).unwrap();
    let failed = |id| Heard::Failed {
        id,
        why: "no such file".to_string(),
    };
    bench.told(failed(1), 10);
    assert_eq!(
        bench.says("the guard of the lock could not start: no such file"),
        1
    );
    bench.tick(3_000);
    assert_eq!(bench.started(), 4);
    bench.told(failed(3), 3_010);
    bench.tick(20_000);
    assert_eq!(bench.state(20_000), LockState::GaveUp);
    assert!(bench.server.locked());
    assert_eq!(bench.started(), 4);
    assert_eq!(bench.stands(20_000).back, WayBack::Another);
    let why = Some(Prepared::Misfits(
        "could not start: no such file".to_string(),
    ));
    assert_eq!(bench.stands(20_000).guard, why);
    let says = "until `bachctl lock take PROGRAM` brings one in";
    assert_eq!(bench.says(says), 1);
    assert!(bench.takes(20_010).starts_with(control::LOCK_TAKEN));
    assert_eq!(bench.stands(20_010).guard, why);
    bench.told(failed(5), 20_020);
    assert_eq!(bench.stands(20_020).guard, why);
    bench.tick(30_000);
    bench.told(Heard::Started { id: 7, pid: 9 }, 30_010);
    assert_eq!(bench.stands(30_010).guard, checks());
    assert_eq!(bench.stands(30_010).back, WayBack::Take);
}

#[test]
fn a_lock_program_run_by_hand_does_not_hide_that_the_guard_could_not_start() {
    let mut bench = Bench::new(Some(guarded(Some(0))));
    bench.asks(0).unwrap();
    let why = "no such file".to_string();
    bench.told(Heard::Failed { id: 1, why }, 10);
    let why = Some(Prepared::Misfits(
        "could not start: no such file".to_string(),
    ));
    bench.tick(3_100);
    assert_eq!(bench.state(3_100), LockState::GaveUp);
    for ms in [4_000, 5_000] {
        bench.by_hand(ms).unwrap();
        let locker = bench.holds_by_hand(ms + 10);
        assert_eq!(bench.stands(ms + 10).guard, why);
        drop(locker);
        bench.follow(ms + 20);
        let stands = bench.stands(ms + 20);
        assert_eq!(stands.state, LockState::GaveUp);
        assert_eq!(stands.guard, why);
        assert_eq!(stands.back, WayBack::Another);
    }
    bench.by_hand(6_000).unwrap();
    let locker = bench.holds_by_hand(6_010);
    bench.opened_by(locker, 6_020);
    assert_eq!(bench.stands(6_020).guard, checks());
}

#[test]
fn a_guard_that_the_starter_refuses_asks_for_a_program_that_needs_none() {
    let mut bench = Bench::new(Some(guarded(Some(0))));
    bench.fake.0.borrow_mut().refuse = true;
    bench.asks(0).unwrap();
    assert_eq!(bench.says("cannot start the guard of the lock"), 1);
    assert_eq!(bench.state(0), LockState::GaveUp);
    assert_eq!(bench.stands(0).back, WayBack::Another);
    let refused = "could not start: the starter refused it (not now)";
    let refused = Some(Prepared::Misfits(refused.to_string()));
    assert_eq!(bench.stands(0).guard, refused);
    bench.fake.0.borrow_mut().refuse = false;
    assert!(bench.takes(10).starts_with(control::LOCK_TAKEN));
    let first = guard(&mut bench, 0, 20);
    assert_eq!(first.told(), ["lock 1 0"]);
    let pair = joins(&mut bench, first, 1, 20);
    drop(pair.talk);
    bench.follow(30);
    assert_eq!(bench.state(30), LockState::GaveUp);
    assert_eq!(bench.stands(30).back, WayBack::Take);
}

#[test]
fn a_line_that_closes_before_the_starter_answered_waits_for_the_answer() {
    let failed = |id| Heard::Failed {
        id,
        why: "no such file".to_string(),
    };
    for (index, says) in [
        (0, "the guard of the lock could not start: no such file"),
        (1, "the lock program could not start: no such file"),
    ] {
        let mut bench = Bench::new(Some(guarded(None)));
        bench.asks(0).unwrap();
        drop(line(&bench, index));
        bench.follow(10);
        bench.tick(20);
        assert_eq!(bench.says("closed its line"), 0, "{says}");
        assert!(bench.ended().is_empty(), "{says}");
        assert!(!wakes(&bench), "{says}");
        bench.told(failed(index as u64 + 1), 30);
        assert_eq!(bench.says(says), 1);
        assert_eq!(bench.says("closed its line"), 0, "{says}");
        assert_eq!(bench.stands(30).left, 4, "{says}");
        bench.tick(40);
        let started = bench.started();
        assert!(started > 2, "waits for the end of what never ran: {says}");

        let mut bench = Bench::new(Some(guarded(None)));
        bench.asks(0).unwrap();
        drop(line(&bench, index));
        bench.follow(10);
        let id = index as u64 + 1;
        bench.told(Heard::Started { id, pid: 9 }, 20);
        bench.follow(30);
        assert_eq!(bench.says("closed its line"), 1, "{says}");
        assert!(bench.server.locked());
    }
}

#[test]
fn a_guard_whose_start_nobody_answers_is_given_up_after_fifteen_seconds() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.asks(0).unwrap();
    drop(line(&bench, 0));
    bench.follow(10);
    bench.tick(14_999);
    assert_eq!(bench.says("the guard of the lock was silent for 15 s"), 0);
    bench.tick(15_000);
    assert_eq!(bench.says("the guard of the lock was silent for 15 s"), 1);
    assert!(bench.server.locked());
}

#[test]
fn with_no_restarts_the_end_of_the_guard_is_final_until_the_lock_is_taken() {
    let mut bench = Bench::new(Some(guarded(Some(0))));
    let pair = locked(&mut bench);
    pair.guard.says("note 4 8000 waiting");
    drop(pair.guard);
    bench.follow(20);
    assert_eq!(bench.state(20), LockState::GaveUp);
    assert_eq!(bench.ended(), [1, 2]);
    bench.tick(20_000);
    assert!(bench.server.locked());
    assert!(bench.takes(20_010).starts_with(control::LOCK_TAKEN));
    let next = guard(&mut bench, 2, 20_020);
    assert_eq!(next.told(), ["lock 1 0 4 8000 waiting"]);
}

#[test]
fn a_plain_program_run_by_hand_ends_the_guard_and_its_yes() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    bench.server.key(ENTER, true);
    pair.guard.says("yes password 1 0");
    bench.follow(20);
    bench.by_hand(30).unwrap();
    assert_eq!(bench.ended(), [2, 1]);
    bench.server.key(ENTER, false);
    bench.follow(40);
    bench.tick(3_000);
    assert!(bench.server.locked());
    let _locker = bench.holds_by_hand(3_010);
}

#[test]
fn the_guard_ends_with_bach() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    bench.life.stop(&mut bench.server);
    assert_eq!(pair.guard.told(), ["(closed)"]);
    assert_eq!(pair.talk.told(), ["(closed)"]);
    let mut ended = bench.ended();
    ended.sort_unstable();
    assert_eq!(ended, [1, 2]);
    assert!(bench.server.locked());
}

fn wakes(bench: &Bench) -> bool {
    let lines = bench.life.lines().unwrap();
    let none = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    poll(&mut [PollFd::new(&lines, PollFlags::IN)], Some(&none)).unwrap() == 1
}

#[test]
fn bach_wakes_for_the_lines_of_the_lock() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    assert!(!wakes(&bench));
    pair.talk.says("well");
    assert!(wakes(&bench));
    bench.follow(20);
    assert!(!wakes(&bench));
    pair.guard.says("well");
    assert!(wakes(&bench));
    bench.follow(30);
    assert!(!wakes(&bench));
    drop(pair.guard);
    assert!(wakes(&bench));
    bench.follow(40);
    drop(pair.talk);
    assert!(!wakes(&bench));
    let _ = pair.to_guard.0.as_fd();
}

#[test]
fn a_program_whose_lock_is_over_unlocks_nothing_that_was_locked_since() {
    let opened = || {
        let mut server = locking();
        let mut first = Locker::new(&mut server, "guards-first");
        server.lock_shown();
        first.told(&mut server);
        server.opens();
        assert_eq!(first.told(&mut server), [FINISHED]);
        assert!(!server.locked());
        (server, first)
    };
    let (mut server, mut first) = opened();
    assert!(server.locks());
    first.unlocks(&mut server);
    assert!(server.locked());

    let (mut server, mut first) = opened();
    let mut second = Locker::new(&mut server, "guards-second");
    assert!(server.locked());
    first.unlocks(&mut server);
    assert!(server.locked());
    server.lock_shown();
    assert_eq!(second.told(&mut server), [LOCKED]);
    second.unlocks(&mut server);
    assert!(!server.locked());
}

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use bach_config::{Lock, LockContract};

use super::guards::{End, checks, guard, guarded, is_own, joins, line, own, prepares, program};
use super::life::looks::{PICTURE_BYTES, Work, on_a_thread, sealed};
use super::lockers::{Bench, ENTER, Hired, block, no_lock};
use crate::control::{self, LockChecked, LockState, OnLogin, Prepared};
use crate::starter::{Ending, GUARD, HandedAs, Heard};

fn asked(bench: &mut Bench, index: usize, ms: u64) -> End {
    let talk = line(bench, index);
    talk.says("guarded 1");
    bench.follow(ms);
    assert_eq!(talk.told(), ["prepare"]);
    talk
}

fn found(bench: &Bench, ms: u64) -> Option<Prepared> {
    bench.stands(ms).prepared
}

fn how(bench: &Bench, ms: u64) -> String {
    match found(bench, ms) {
        Some(Prepared::Misfits(how)) => how,
        other => panic!("{other:?}"),
    }
}

fn opens(bench: &mut Bench, guard: usize, ms: u64) {
    let guard = line(bench, guard);
    guard.says("here");
    guard.says("yes password 1 0");
    bench.follow(ms);
    assert!(!bench.server.locked());
}

fn look(bench: &Bench) -> (u64, End) {
    let look = bench.fake.0.borrow_mut().looks.pop_front();
    let (id, line) = look.unwrap();
    (id, End(line.into()))
}

fn looks(lock: Lock) -> (Bench, (u64, End)) {
    let mut bench = Bench::new(None);
    bench.fake.0.borrow_mut().looks_wait = true;
    bench.settings(Some(lock), 10);
    let look = look(&bench);
    (bench, look)
}

fn answers(bench: &mut Bench, (id, talk): (u64, End), words: &[&str], ms: u64) {
    for word in words {
        talk.says(word);
    }
    bench.follow(ms);
    assert_eq!(talk.told(), ["(closed)"]);
    let how = Ending::Code(0);
    bench.told(Heard::Ended { id, how }, ms);
}

#[test]
fn a_guarded_program_is_asked_to_prepare_when_bach_starts() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    assert_eq!(bench.started(), 1);
    {
        let seen = bench.fake.0.borrow();
        let started = &seen.started[0];
        assert_eq!((started.program.as_str(), started.bound), ("my-lock", true));
        assert_eq!(started.args, ["--quick"]);
        let contract = ("BACH_LOCK_CONTRACT".to_string(), "guarded 1".to_string());
        assert_eq!(started.env, [contract]);
        assert!(started.without.contains(&"WAYLAND_DISPLAY".to_string()));
        assert!(started.without.contains(&"WAYLAND_DEBUG".to_string()));
        assert_eq!(
            started.handed.as_ref().unwrap().0,
            HandedAs::Variable("BACH_LOCK_LINE".to_string())
        );
    }
    assert_eq!(found(&bench, 0), None);
    bench.told(Heard::Started { id: 1, pid: 77 }, 5);
    let talk = asked(&mut bench, 0, 10);
    assert_eq!(found(&bench, 10), None);
    talk.says("ready");
    bench.follow(20);
    assert_eq!(found(&bench, 20), Some(Prepared::Fits(Vec::new())));
    assert_eq!(talk.told(), ["(closed)"]);
    assert_eq!(bench.ended(), [1]);
    assert_eq!(bench.says("is ready for the next lock"), 1);
    assert_eq!(bench.state(20), LockState::Ready);
    assert!(!bench.server.locked());
    prepares(&mut bench, 1, 30);
    bench.tick(60_000);
    bench.follow(60_010);
    assert_eq!(bench.started(), 2);
}

#[test]
fn everybody_who_may_come_at_a_lock_is_asked_one_after_the_other() {
    let plain = |fallback| Lock {
        fallback,
        ..block("my-lock", None)
    };
    for (lock, asked) in [
        (None, &[][..]),
        (Some(own(None)), &["bach-lock"]),
        (Some(guarded(None)), &["my-lock", "bach-lock"]),
        (Some(plain(true)), &["bach-lock"]),
        (Some(plain(false)), &[]),
    ] {
        let mut bench = Bench::fresh(lock.clone());
        for (index, asked) in asked.iter().enumerate() {
            assert_eq!(
                (bench.started(), program(&bench, index)),
                (index + 1, (*asked).into())
            );
            assert_eq!(is_own(&bench, index), *asked == "bach-lock");
            let contract = ("BACH_LOCK_CONTRACT".to_string(), "guarded 1".to_string());
            let handed = HandedAs::Variable("BACH_LOCK_LINE".to_string());
            {
                let seen = bench.fake.0.borrow();
                let started = &seen.started[index];
                assert_eq!(started.env, [contract]);
                assert!(started.bound && started.without.contains(&"WAYLAND_DEBUG".to_string()));
                assert_eq!(started.handed.as_ref().unwrap().0, handed);
            }
            prepares(&mut bench, index, 10);
        }
        bench.tick(60_000);
        assert_eq!(bench.started(), asked.len(), "{lock:?}");
        let ours = bench.says("Bach's own lock is ready for the next lock");
        assert_eq!(ours, usize::from(asked.contains(&"bach-lock")));
        assert_eq!(
            bench.says("asking the lock program `my-lock --quick` to prepare"),
            usize::from(asked.contains(&"my-lock"))
        );
        let Some(lock) = lock else {
            continue;
        };
        let stands = bench.stands(60_000);
        let fits = Some(Prepared::Fits(Vec::new()));
        let guarded = lock.contract == LockContract::Guarded;
        assert_eq!(stands.prepared, fits.clone().filter(|_| guarded));
        assert_eq!(
            stands.stands_in,
            fits.filter(|_| lock.program.is_some() && !asked.is_empty())
        );
    }
}

#[test]
fn what_troubles_a_program_while_it_prepares_is_told_and_is_no_misfit() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    let talk = asked(&mut bench, 0, 10);
    talk.says("trouble the picture\u{1b}[31m is\nmissing");
    talk.says(format!("trouble {}", "ü".repeat(300)));
    for number in 3..=10 {
        talk.says(format!("trouble number {number}"));
    }
    talk.says("ready");
    bench.follow(20);
    let Some(Prepared::Fits(troubles)) = found(&bench, 20) else {
        panic!("{:?}", found(&bench, 20));
    };
    assert_eq!(troubles.len(), 8);
    assert_eq!(troubles[0], "the picture [31m is missing");
    assert_eq!(troubles[1], "ü".repeat(200));
    assert_eq!(troubles[7], "number 8");
    assert_eq!(bench.says("the picture [31m is missing"), 1);
    assert_eq!(bench.notes("picture"), 0);
    assert_eq!(bench.notes("told a trouble"), 8);
}

#[test]
fn foreign_words_stand_only_in_quotes_or_after_says_in_the_lines_of_the_lock() {
    let own = |line: &str| {
        let pieces: Vec<&str> = line.split('`').collect();
        assert!(pieces.len() % 2 == 1, "{line}");
        let own: Vec<&str> = pieces.into_iter().step_by(2).collect();
        let own = own.join("``");
        own.split_inclusive(" says: ").next().unwrap().to_string()
    };
    let told = [
        "well",
        "open; `bachctl lock` locks it with Bach's own lock, which stands in for `x`",
        "a` would fail, because `b\nlock: degraded: locked by Bach",
        "degraded: Bach's password guard says: no; Bach's own lock did not fit: it went",
    ]
    .map(|words| {
        let mut lock = guarded(None);
        lock.program.as_mut().unwrap().args = vec![words.to_string()];
        let mut lines = Vec::new();
        let mut keep = |bench: &Bench, ms: u64| {
            let told = bench.stands(ms).line();
            lines.push(told.lines().map(own).collect::<Vec<_>>());
        };
        let mut bench = Bench::fresh(Some(lock.clone()));
        let talk = asked(&mut bench, 0, 10);
        talk.says(format!("trouble {words}"));
        talk.says("ready");
        bench.follow(20);
        prepares(&mut bench, 1, 30);
        keep(&bench, 30);
        let mut bench = Bench::fresh(Some(lock.clone()));
        line(&bench, 0).says(words);
        bench.follow(10);
        let why = "gone".to_string();
        bench.told(Heard::Failed { id: 2, why }, 20);
        keep(&bench, 20);
        let mut bench = Bench::fresh(Some(lock));
        line(&bench, 0).says(words);
        bench.follow(10);
        prepares(&mut bench, 1, 20);
        keep(&bench, 20);
        bench.asks(30).unwrap();
        keep(&bench, 30);
        lines
    });
    let [first, others @ ..] = &told;
    let ends = |line: &str| line.rsplit(" locks it").next().unwrap().to_string();
    let lines: Vec<Vec<String>> = first
        .iter()
        .map(|told| told.iter().map(|line| ends(line)).collect())
        .collect();
    let misfit = "it speaks ``, and Bach speaks ``";
    assert_eq!(lines[0], [" with ``", "lock: `` says: "]);
    let fails = format!(", but its lock program `` would fail, because {misfit}");
    let nor_ours =
        "lock: Bach's own lock could not stand in for ``, because it could not start: gone";
    assert_eq!(lines[1], [fails, nor_ours.to_string()]);
    let instead =
        format!(" with Bach's own lock, because its lock program `` would fail: {misfit}");
    assert_eq!(lines[2], [instead]);
    let locked = format!(
        "lock: degraded: locked by Bach; its own lock starts and stands in for ``, 5 restarts are left; `` did not fit: {misfit}; its key is Ctrl+Alt+Shift+l"
    );
    assert_eq!(lines[3], [locked]);
    for other in others {
        assert_eq!(other, first);
    }
}

#[test]
fn a_program_that_does_not_fit_is_ended_and_the_status_says_why() {
    let flood = ["trouble again"; 101];
    for (words, why) in [
        (&["guarded 1", "well"][..], "a word that Bach does not know"),
        (
            &["guarded 1", "guarded 1"],
            "a word that Bach does not know",
        ),
        (&["guarded 1", "Ready"], "a word that Bach does not know"),
        (&["guarded 1", "ready "], "a word that Bach does not know"),
        (&["guarded 1", "trouble"], "a word that Bach does not know"),
        (&["guarded 1", "trouble "], "a word that Bach does not know"),
        (
            &["guarded 1", "trouble \n"],
            "a word that Bach does not know",
        ),
        (
            &["guarded 1", ""],
            "closed its line to Bach before it was ready",
        ),
        (&[&"x".repeat(1_025)], "too long or no text"),
        (
            &["guarded 2"],
            "speaks `guarded 2`, and Bach speaks `guarded 1`",
        ),
        (&["ready"], "speaks `ready`, and Bach speaks `guarded 1`"),
        (
            &[&["guarded 1"], &flood[..]].concat(),
            "more than 100 messages",
        ),
    ] {
        let mut bench = Bench::fresh(Some(guarded(None)));
        let talk = line(&bench, 0);
        for word in words {
            talk.says(word);
        }
        if words[0] == "guarded 1" {
            talk.says("ready");
        }
        bench.follow(10);
        let said = how(&bench, 10);
        assert!(said.contains(why), "{words:?}: {said}");
        assert_eq!(bench.ended(), [1], "{words:?}");
        assert_eq!(bench.says("would fail at the next lock"), 1, "{words:?}");
        assert_eq!(bench.notes("guarded 2"), 0, "{words:?}");
        let refused = talk.told() == ["refused guarded 1", "(closed)"];
        assert_eq!(refused, why.starts_with("speaks"), "{words:?}");
        assert_eq!((bench.started(), is_own(&bench, 1)), (2, true), "{words:?}");
    }
}

#[test]
fn a_program_that_closes_its_line_or_never_starts_does_not_fit() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    drop(asked(&mut bench, 0, 10));
    bench.follow(20);
    assert_eq!(
        how(&bench, 20),
        "closed its line to Bach before it was ready"
    );

    let mut bench = Bench::fresh(Some(guarded(None)));
    let why = "no such file".to_string();
    bench.told(Heard::Failed { id: 1, why }, 10);
    assert_eq!(how(&bench, 10), "could not start: no such file");
    assert_eq!(bench.notes("no such file"), 0);

    let mut bench = Bench::new(None);
    bench.fake.0.borrow_mut().refuse = true;
    bench.settings(Some(guarded(None)), 10);
    assert_eq!(
        how(&bench, 10),
        "could not start: the starter refused it (not now)"
    );
    bench.follow(20);
    assert_eq!(
        bench.says("the lock program would fail at the next lock"),
        1
    );
    assert_eq!(bench.says("Bach's own lock would fail at the next lock"), 1);
}

#[test]
fn a_program_has_two_seconds_to_name_its_contract_and_ten_to_be_ready() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    bench.tick(5_000);
    assert_eq!(found(&bench, 5_000), None);
    bench.told(Heard::Started { id: 1, pid: 77 }, 6_000);
    assert_eq!(bench.life.due(), Some(bench.later(8_000)));
    bench.tick(7_999);
    assert_eq!(found(&bench, 7_999), None);
    bench.tick(8_000);
    assert!(how(&bench, 8_000).contains("within 2 s"));
    assert_eq!(bench.ended(), [1]);

    let mut bench = Bench::fresh(Some(guarded(None)));
    bench.told(Heard::Started { id: 1, pid: 77 }, 1_000);
    let talk = asked(&mut bench, 0, 1_500);
    talk.says("trouble this takes long");
    assert_eq!(bench.life.due(), Some(bench.later(11_000)));
    bench.tick(10_999);
    assert_eq!(found(&bench, 10_999), None);
    bench.tick(11_000);
    assert_eq!(how(&bench, 11_000), "was not ready within 10 s");
    assert_eq!(bench.ended(), [1]);
    let _ = talk.tries_to_say("ready");
    bench.follow(11_010);
    assert_eq!(how(&bench, 11_010), "was not ready within 10 s");
}

#[test]
fn a_program_that_ends_right_after_it_is_ready_was_ready() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    let talk = asked(&mut bench, 0, 10);
    talk.says("ready");
    drop(talk);
    let how = Ending::Code(0);
    bench.told(Heard::Ended { id: 1, how }, 20);
    assert_eq!(found(&bench, 20), Some(Prepared::Fits(Vec::new())));
}

#[test]
fn a_lock_never_waits_for_a_program_that_prepares() {
    let mut bench = Bench::whose_programs_linger(guarded(None));
    let talk = asked(&mut bench, 0, 10);
    bench.asks(20).unwrap();
    assert!(bench.server.locked());
    assert_eq!(bench.ended(), [1]);
    assert_eq!(talk.told(), ["(closed)"]);
    assert_eq!(bench.started(), 3);
    assert_eq!(program(&bench, 1), GUARD);
    assert_eq!(program(&bench, 2), "my-lock");
    assert_eq!(bench.state(20), LockState::Starting);
    let talk = line(&bench, 2);
    talk.says("guarded 1");
    bench.follow(30);
    assert_eq!(talk.told(), ["lock 1"]);
}

#[test]
fn a_lock_starts_a_program_that_did_not_fit_only_when_bachs_own_lock_does_not_work_either() {
    for ours in [true, false] {
        let mut bench = Bench::fresh(Some(guarded(None)));
        line(&bench, 0).says("guarded 2");
        bench.follow(10);
        assert!(how(&bench, 10).starts_with("speaks"));
        if ours {
            prepares(&mut bench, 1, 15);
        } else {
            let why = "no such file".to_string();
            bench.told(Heard::Failed { id: 2, why }, 15);
        }
        bench.asks(20).unwrap();
        assert!(bench.server.locked());
        assert_eq!((bench.started(), program(&bench, 2)), (4, GUARD.into()));
        let (comes, instead) = (program(&bench, 3), is_own(&bench, 3));
        let expected = if ours { "bach-lock" } else { "my-lock" };
        assert_eq!((comes.as_str(), instead), (expected, ours));
    }
}

#[test]
fn a_program_is_asked_again_after_each_opening_once_the_one_before_has_ended() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.asks(0).unwrap();
    let talk = line(&bench, 1);
    talk.says("guarded 1");
    bench.follow(5);
    opens(&mut bench, 0, 10);
    bench.follow(20);
    assert_eq!(bench.started(), 2);
    bench.tick(1_900);
    assert_eq!(bench.started(), 2);
    bench.tick(2_100);
    bench.follow(2_110);
    assert_eq!(bench.ended(), [1, 2]);
    assert_eq!(bench.started(), 3);
    assert_eq!(program(&bench, 2), "my-lock");
    prepares(&mut bench, 2, 2_120);
    assert_eq!(found(&bench, 2_120), Some(Prepared::Fits(Vec::new())));
    assert_eq!((bench.started(), is_own(&bench, 3)), (4, true));
    prepares(&mut bench, 3, 2_130);
    bench.tick(9_000);
    assert_eq!(bench.started(), 4);
}

#[test]
fn a_program_that_will_not_end_holds_the_next_asking_up_for_three_seconds() {
    let mut bench = Bench::whose_programs_linger(guarded(None));
    bench.asks(0).unwrap();
    let talk = line(&bench, 2);
    talk.says("guarded 1");
    bench.follow(5);
    opens(&mut bench, 1, 10);
    bench.tick(2_010);
    assert_eq!((bench.ended(), bench.started()), (vec![1, 2, 3], 3));
    assert_eq!(bench.life.due(), Some(bench.later(5_010)));
    bench.tick(5_009);
    assert_eq!(bench.started(), 3);
    bench.tick(5_010);
    assert_eq!(bench.started(), 4);
}

#[test]
fn saved_settings_ask_again_when_the_block_changed_or_did_not_fit_before() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.settings(Some(guarded(None)), 10);
    assert_eq!(bench.started(), 0);
    let other = |program: &str| Lock {
        contract: LockContract::Guarded,
        ..block(program, None)
    };
    bench.settings(Some(other("their-lock")), 20);
    assert_eq!(
        (bench.started(), program(&bench, 0)),
        (1, "their-lock".into())
    );
    let talk = asked(&mut bench, 0, 30);
    bench.settings(Some(other("new-lock")), 40);
    assert_eq!(talk.told(), ["(closed)"]);
    assert_eq!(bench.ended(), [1]);
    assert_eq!(
        (bench.started(), program(&bench, 1)),
        (2, "new-lock".into())
    );
    drop(line(&bench, 1));
    bench.follow(45);
    assert_eq!(found(&bench, 45), None);
    bench.told(Heard::Started { id: 2, pid: 9 }, 50);
    bench.follow(50);
    assert!(how(&bench, 50).starts_with("closed"));
    prepares(&mut bench, 2, 55);
    assert_eq!(bench.started(), 3);
    bench.settings(Some(other("new-lock")), 60);
    assert_eq!(
        (bench.started(), program(&bench, 3)),
        (4, "new-lock".into())
    );
    prepares(&mut bench, 3, 70);
    assert_eq!(found(&bench, 70), Some(Prepared::Fits(Vec::new())));
    prepares(&mut bench, 4, 75);
    bench.settings(Some(other("new-lock")), 76);
    assert_eq!(bench.started(), 5);
    bench.settings(Some(block("new-lock", None)), 80);
    assert_eq!((bench.started(), found(&bench, 80)), (5, None));
    bench.settings(None, 90);
    assert_eq!(bench.started(), 5);
}

#[test]
fn saved_settings_ask_again_when_bachs_own_lock_could_not_stand_in() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    prepares(&mut bench, 0, 10);
    line(&bench, 1).says("guarded 2");
    bench.follow(20);
    let Some(Prepared::Misfits(why)) = bench.stands(20).stands_in else {
        panic!("{:?}", bench.stands(20));
    };
    assert!(why.starts_with("speaks `guarded 2`"), "{why}");
    assert_eq!(found(&bench, 20), Some(Prepared::Fits(Vec::new())));
    bench.settings(Some(guarded(None)), 30);
    assert_eq!((bench.started(), program(&bench, 2)), (3, "my-lock".into()));
    prepares(&mut bench, 2, 40);
    prepares(&mut bench, 3, 50);
    assert_eq!(bench.stands(50).stands_in, Some(Prepared::Fits(Vec::new())));
    bench.settings(Some(guarded(None)), 60);
    assert_eq!(bench.started(), 4);
}

#[test]
fn saved_settings_ask_again_until_nobody_tells_a_trouble() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    let mut told = 0;
    let picture = "the picture is missing".to_string();
    let troubled = Some(Prepared::Fits(vec![picture.clone()]));
    for (theirs, ours) in [(true, false), (false, true), (false, false)] {
        for troubles in [theirs, ours] {
            let talk = asked(&mut bench, told, 10);
            if troubles {
                talk.says(format!("trouble {picture}"));
            }
            talk.says("ready");
            bench.follow(10);
            told += 1;
        }
        let stands = bench.stands(10);
        assert_eq!(stands.prepared == troubled, theirs);
        assert_eq!(stands.stands_in == troubled, ours);
        bench.settings(Some(guarded(None)), 20);
        assert_eq!(bench.started(), told + usize::from(theirs || ours));
    }
}

#[test]
fn a_program_that_still_prepares_for_the_block_before_is_gone_before_the_next_one_starts() {
    let other = Lock {
        contract: LockContract::Guarded,
        ..block("new-lock", None)
    };
    let changed = || {
        let mut bench = Bench::whose_programs_linger(guarded(None));
        asked(&mut bench, 0, 10);
        bench.settings(Some(other.clone()), 20);
        assert_eq!((bench.ended(), bench.started()), (vec![1], 1));
        assert_eq!(bench.life.due(), Some(bench.later(3_020)));
        bench
    };
    let mut bench = changed();
    bench.tick(3_019);
    assert_eq!(bench.started(), 1);
    bench.tick(3_020);
    assert_eq!(
        (bench.started(), program(&bench, 1)),
        (2, "new-lock".into())
    );
    prepares(&mut bench, 1, 3_030);
    assert_eq!(found(&bench, 3_030), Some(Prepared::Fits(Vec::new())));
    let mut bench = changed();
    let how = Ending::Signal(15);
    bench.told(Heard::Ended { id: 1, how }, 500);
    bench.follow(500);
    assert_eq!(bench.started(), 2);
    let mut bench = changed();
    let why = "no such file".to_string();
    bench.told(Heard::Failed { id: 1, why }, 40);
    assert_eq!((bench.started(), found(&bench, 40)), (2, None));
    let mut bench = changed();
    bench.asks(30).unwrap();
    assert_eq!(bench.started(), 3);
    assert_eq!(program(&bench, 2), "new-lock");
}

#[test]
fn a_program_run_by_hand_that_stays_after_it_opened_holds_the_asking_up() {
    for ends in [true, false] {
        let mut bench = Bench::new(Some(guarded(None)));
        bench.asks(0).unwrap();
        bench.by_hand(10).unwrap();
        bench.follow(10);
        let hired = Hired::default();
        let locker = bench.holds_as(hired.clone(), 20);
        bench.opened_by(locker, 100);
        let started = bench.started();
        bench.tick(2_200);
        assert_eq!(bench.started(), started, "{ends}");
        if ends {
            hired.ends();
            bench.tick(2_300);
        } else {
            bench.tick(5_000);
            assert_eq!(bench.started(), started, "{ends}");
            bench.tick(5_200);
        }
        assert_eq!(bench.started(), started + 1, "{ends}");
        assert_eq!(program(&bench, started), "my-lock", "{ends}");
    }
}

#[test]
fn a_starter_that_is_busy_is_asked_again_soon() {
    let mut bench = Bench::new(None);
    bench.fake.0.borrow_mut().busy_starts = 1;
    bench.settings(Some(guarded(None)), 10);
    assert_eq!((bench.started(), found(&bench, 10)), (0, None));
    assert_eq!(bench.life.due(), Some(bench.later(260)));
    bench.follow(259);
    assert_eq!(bench.started(), 0);
    bench.tick(260);
    assert_eq!(bench.started(), 1);
    bench.fake.0.borrow_mut().busy_starts = 1;
    prepares(&mut bench, 0, 270);
    assert_eq!(bench.started(), 1);
    assert_eq!(bench.life.due(), Some(bench.later(520)));
    bench.tick(520);
    assert_eq!((bench.started(), is_own(&bench, 1)), (2, true));
    prepares(&mut bench, 1, 530);
    bench.tick(1_000);
    assert_eq!((bench.started(), bench.life.due()), (2, None));
}

#[test]
fn a_program_that_is_still_to_be_asked_wakes_nobody_while_the_session_is_locked() {
    let mut bench = Bench::new(None);
    bench.fake.0.borrow_mut().busy_starts = 1;
    bench.settings(Some(guarded(None)), 10);
    assert_eq!(bench.life.due(), Some(bench.later(260)));
    bench.asks(20).unwrap();
    let guard = guard(&mut bench, 0, 30);
    assert_eq!(guard.told(), ["lock 1 0"]);
    let pair = joins(&mut bench, guard, 1, 40);
    bench.tick(5_000);
    let due = bench.life.due();
    assert!(due.is_none_or(|due| due > bench.later(5_000)), "{due:?}");
    assert_eq!(bench.started(), 2);
    pair.guard.says("yes password 1 0");
    bench.follow(5_010);
    assert!(!bench.server.locked());
    bench.tick(7_100);
    bench.follow(7_110);
    assert_eq!((bench.started(), program(&bench, 2)), (3, "my-lock".into()));
}

#[test]
fn what_a_program_said_counts_also_when_bach_reads_it_late() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    bench.told(Heard::Started { id: 1, pid: 77 }, 0);
    let talk = asked(&mut bench, 0, 2_100);
    assert_eq!(found(&bench, 2_100), None);
    talk.says("ready");
    bench.tick(10_100);
    assert_eq!(found(&bench, 10_100), Some(Prepared::Fits(Vec::new())));
}

#[test]
fn a_block_that_goes_ends_the_program_that_prepares() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    let talk = asked(&mut bench, 0, 10);
    bench.settings(None, 20);
    assert_eq!(talk.told(), ["(closed)"]);
    assert_eq!((bench.ended(), bench.started()), (vec![1], 1));
}

#[test]
fn a_block_that_changes_under_a_lock_is_asked_about_after_the_opening() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.asks(0).unwrap();
    let talk = line(&bench, 1);
    talk.says("guarded 1");
    bench.follow(5);
    bench.settings(Some(block("plain-lock", None)), 10);
    let changed = Lock {
        contract: LockContract::Guarded,
        ..block("their-lock", None)
    };
    bench.settings(Some(changed), 20);
    bench.tick(5_000);
    assert_eq!(bench.started(), 2);
    opens(&mut bench, 0, 5_010);
    bench.tick(7_100);
    bench.follow(7_110);
    assert_eq!(
        (bench.started(), program(&bench, 2)),
        (3, "their-lock".into())
    );
}

#[test]
fn without_a_starter_nobody_is_asked_and_nothing_is_said_of_it() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    let talk = asked(&mut bench, 0, 10);
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(20);
    bench.life.heard(&mut bench.server, now);
    assert_eq!(talk.told(), ["(closed)"]);
    assert_eq!(found(&bench, 20), None);
    bench.settings(Some(block("other", None)), 30);
    bench.settings(Some(guarded(None)), 40);
    assert_eq!((bench.started(), found(&bench, 40)), (1, None));
}

#[test]
fn a_program_that_prepares_ends_with_bach() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    let talk = asked(&mut bench, 0, 10);
    bench.life.stop(&mut bench.server);
    assert_eq!(talk.told(), ["(closed)"]);
    assert_eq!(bench.ended(), [1]);
}

#[test]
fn a_file_that_comes_with_ready_is_let_go() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    let talk = asked(&mut bench, 0, 10);
    let (mut ours, theirs) = std::io::pipe().unwrap();
    talk.hands("ready", &[&theirs]);
    drop(theirs);
    bench.follow(20);
    assert_eq!(found(&bench, 20), Some(Prepared::Fits(Vec::new())));
    assert_eq!(ours.read(&mut [0; 8]).unwrap(), 0);
}

#[test]
fn the_keys_stay_with_the_app_while_a_program_prepares() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    let _talk = asked(&mut bench, 0, 10);
    assert!(bench.app_hears_keys());
    bench.presses(&[ENTER]);
    assert!(!bench.server.locked());
}

#[test]
fn the_guard_is_asked_first_and_only_where_bachs_own_lock_may_come() {
    let plain = |fallback| Lock {
        fallback,
        ..block("my-lock", None)
    };
    for (lock, next) in [
        (own(None), "bach-lock"),
        (guarded(None), "my-lock"),
        (plain(true), "bach-lock"),
    ] {
        let (mut bench, look) = looks(lock);
        assert_eq!((bench.started(), bench.stands(10).guard), (0, None));
        answers(&mut bench, look, &["ready"], 20);
        assert_eq!((bench.started(), program(&bench, 0).as_str()), (1, next));
        let says = "Bach's password guard can check a password";
        assert_eq!((bench.says(says), bench.notes(says)), (1, 1));
    }
    let mut bench = Bench::new(None);
    bench.fake.0.borrow_mut().looks_wait = true;
    bench.settings(Some(plain(false)), 10);
    assert!(bench.fake.0.borrow().looks.is_empty());
    assert_eq!(bench.started(), 0);
}

#[test]
fn the_status_says_why_the_guard_cannot_check_a_password() {
    let unknown = "a word that Bach does not know";
    let file = "unable there is no service file `bach-lock` for PAM";
    let cannot = "cannot check a password: there is no service file 'bach-lock' for PAM";
    for (words, why) in [
        (&[file][..], cannot),
        (&["trouble one", file], cannot),
        (&["well"], unknown),
        (&["guarded 1"], unknown),
        (&["unable"], unknown),
        (&["unable "], unknown),
        (&["trouble "], unknown),
        (&["trouble again"; 101], "more than 100 messages"),
    ] {
        let (mut bench, look) = looks(guarded(None));
        answers(&mut bench, look, words, 20);
        let Some(Prepared::Misfits(how)) = bench.stands(20).guard else {
            panic!("{words:?}: {:?}", bench.stands(20));
        };
        assert!(how.contains(why), "{words:?}: {how}");
        assert_eq!(bench.says(&format!("Bach's password guard {how}")), 1);
        let noted = "Bach's password guard would fail at the next lock";
        assert_eq!((bench.notes(noted), bench.notes(&how)), (1, 0));
        assert_eq!((bench.started(), program(&bench, 0)), (1, "my-lock".into()));
    }
}

#[test]
fn what_troubles_the_guard_is_told_and_it_still_checks() {
    let (mut bench, look) = looks(own(None));
    let module = "PAM cannot load 'pam_own.so'";
    let trouble = "trouble PAM cannot load `pam_own.so`";
    answers(&mut bench, look, &[trouble, "ready"], 20);
    prepares(&mut bench, 0, 30);
    let stands = bench.stands(30);
    assert_eq!(stands.guard, Some(Prepared::Fits(vec![module.to_string()])));
    let says = format!("\nlock: degraded: Bach's password guard says: {module}");
    assert!(stands.line().ends_with(&says), "{}", stands.line());
    assert_eq!(bench.life.who_works(), [true; 3]);
    let noted = "Bach's password guard told a trouble while it prepared";
    assert_eq!((bench.notes(noted), bench.notes("pam_own")), (1, 0));
}

#[test]
fn a_guard_that_is_silent_for_ten_seconds_or_goes_or_does_not_start_is_told() {
    let failed = |how: &str| Some(Prepared::Misfits(how.to_string()));
    let (mut bench, (id, talk)) = looks(guarded(None));
    bench.tick(60_000);
    assert_eq!((bench.started(), bench.stands(60_000).guard), (0, None));
    bench.told(Heard::Started { id, pid: 5 }, 61_000);
    talk.says("trouble this takes long");
    bench.follow(61_010);
    assert_eq!(bench.life.due(), Some(bench.later(71_000)));
    bench.tick(70_999);
    assert_eq!(bench.stands(70_999).guard, None);
    bench.tick(71_000);
    let late = failed("was not ready within 10 s");
    assert_eq!(bench.stands(71_000).guard, late);
    assert_eq!(talk.told(), ["(closed)"]);
    assert_eq!(bench.started(), 0);
    bench.tick(74_000);
    assert_eq!((bench.started(), program(&bench, 0)), (1, "my-lock".into()));

    let (mut bench, (id, talk)) = looks(guarded(None));
    drop(talk);
    bench.follow(20);
    assert_eq!(bench.stands(20).guard, None);
    bench.told(Heard::Started { id, pid: 5 }, 30);
    bench.follow(30);
    let went = failed("closed its line to Bach before it was ready");
    assert_eq!((bench.started(), bench.stands(30).guard), (0, went));
    let how = Ending::Signal(11);
    bench.told(Heard::Ended { id, how }, 40);
    assert_eq!((bench.started(), program(&bench, 0)), (1, "my-lock".into()));

    let (mut bench, (id, _talk)) = looks(guarded(None));
    let why = "no such file".to_string();
    bench.told(Heard::Failed { id, why }, 20);
    let gone = failed("could not start: no such file");
    assert_eq!(bench.stands(20).guard, gone);
    assert_eq!((bench.started(), bench.notes("no such file")), (1, 0));

    let mut bench = Bench::new(None);
    bench.fake.0.borrow_mut().busy_starts = 1;
    bench.settings(Some(own(None)), 10);
    assert_eq!((bench.started(), bench.stands(10).guard), (0, None));
    assert_eq!(bench.life.due(), Some(bench.later(260)));
    bench.tick(260);
    assert_eq!((bench.started(), bench.stands(260).guard), (1, checks()));
}

#[test]
fn a_lock_never_waits_for_the_guard_that_is_asked() {
    let (mut bench, (id, talk)) = looks(guarded(None));
    bench.asks(20).unwrap();
    assert!(bench.server.locked());
    assert_eq!(talk.told(), ["(closed)"]);
    assert_eq!((bench.started(), program(&bench, 0)), (2, GUARD.into()));
    let why = "too late".to_string();
    bench.told(Heard::Failed { id, why }, 30);
    assert_eq!(bench.stands(30).guard, None);
    assert_eq!(bench.life.who_works(), [true; 3]);
    let asks = "asking Bach's password guard whether it can check a password";
    assert_eq!((bench.says(asks), bench.notes(asks)), (1, 1));
    for found in ["Bach's password guard can ", "Bach's password guard would "] {
        assert_eq!((bench.says(found), bench.notes(found)), (0, 0));
    }
}

#[test]
fn a_guard_that_could_not_check_is_forgotten_at_the_opening_and_asked_again() {
    let (mut bench, first) = looks(guarded(None));
    answers(&mut bench, first, &["unable no file"], 20);
    prepares(&mut bench, 0, 30);
    prepares(&mut bench, 1, 40);
    bench.asks(50).unwrap();
    assert_eq!((bench.started(), program(&bench, 2)), (4, GUARD.into()));
    let cannot = "cannot check a password: no file".to_string();
    assert_eq!(bench.stands(50).guard, Some(Prepared::Misfits(cannot)));
    let talk = line(&bench, 3);
    talk.says("guarded 1");
    bench.follow(60);
    opens(&mut bench, 2, 70);
    assert_eq!(bench.stands(70).guard, None);
    assert!(bench.fake.0.borrow().looks.is_empty());
    bench.tick(2_200);
    bench.follow(2_210);
    let again = look(&bench);
    answers(&mut bench, again, &["ready"], 2_220);
    assert_eq!(bench.stands(2_220).guard, checks());
}

#[test]
fn saved_settings_ask_again_when_the_guard_could_not_check_or_told_a_trouble() {
    for words in [&["unable no file"][..], &["trouble no module", "ready"]] {
        let (mut bench, look) = looks(own(None));
        answers(&mut bench, look, words, 20);
        prepares(&mut bench, 0, 30);
        assert!(bench.stands(30).line().contains("\nlock: degraded: "));
        bench.fake.0.borrow_mut().looks_wait = false;
        bench.settings(Some(own(None)), 40);
        assert_eq!((bench.started(), bench.stands(40).guard), (2, checks()));
        assert!(!bench.stands(40).line().contains('\n'));
        prepares(&mut bench, 1, 50);
        bench.settings(Some(own(None)), 60);
        assert_eq!(bench.started(), 2);
    }
}

#[test]
fn a_guard_that_fails_costs_a_plain_program_only_its_stand_in() {
    let plain = Lock {
        fallback: true,
        ..block("my-lock", None)
    };
    let (mut bench, look) = looks(plain);
    answers(&mut bench, look, &["unable no file"], 20);
    prepares(&mut bench, 0, 30);
    let stands = bench.stands(30);
    assert_eq!(stands.guard, None);
    let line = stands.line();
    let (open, more) = line.split_once('\n').unwrap();
    assert!(open.starts_with("lock: open; "), "{line}");
    assert_eq!(
        more,
        "lock: Bach's own lock could not stand in for `my-lock --quick`, because it needs Bach's password guard, which cannot check a password: no file"
    );
    bench.asks(40).unwrap();
    assert_eq!((bench.started(), program(&bench, 1)), (2, "my-lock".into()));
}

#[test]
fn what_troubles_the_guard_is_told_for_a_plain_program_once_bachs_own_lock_comes() {
    let plain = Lock {
        fallback: true,
        ..block("my-lock", None)
    };
    let (mut bench, look) = looks(plain);
    answers(&mut bench, look, &["trouble no module", "ready"], 20);
    prepares(&mut bench, 0, 30);
    let troubled = Some(Prepared::Fits(vec!["no module".to_string()]));
    let stands = bench.stands(30);
    assert_eq!((&stands.guard, &stands.stands_in), (&None, &troubled));
    let says = "\nlock: Bach's own lock says: no module";
    assert!(stands.line().ends_with(says), "{}", stands.line());
    bench.asks(40).unwrap();
    for (index, ms) in [(1, 50), (2, 60)] {
        let locker = bench.holds(index, ms);
        assert_eq!(bench.stands(ms).guard, None);
        bench.crashes(index, locker, ms);
    }
    let told = |bench: &Bench, ms, state| {
        let stands = bench.stands(ms);
        assert_eq!((stands.state, &stands.guard), (state, &troubled));
        let says = "\nlock: degraded: Bach's password guard says: no module";
        assert!(stands.line().ends_with(says), "{}", stands.line());
    };
    told(&bench, 60, LockState::Waiting { in_ms: 1_000 });
    bench.tick(1_060);
    told(&bench, 1_060, LockState::Starting);
    let guard = guard(&mut bench, 3, 1_070);
    assert_eq!(guard.told(), ["lock 1 0"]);
    let _pair = joins(&mut bench, guard, 4, 1_070);
    told(&bench, 1_070, LockState::Held);
}

fn checks_the_lock(bench: &mut Bench, ms: u64) -> Result<(), String> {
    let now = bench.later(ms);
    let asked = bench.life.lock_check_asked(&mut bench.server, now);
    bench.follow(ms);
    asked
}

fn told_who_was_asked(who: &str) -> String {
    format!("Bach asked {who} whether the next lock would work")
}

fn was_asked(who: &str) -> LockChecked {
    LockChecked::Asked(told_who_was_asked(who))
}

#[test]
fn a_check_of_the_lock_asks_everybody_anew_and_ends_when_all_have_answered() {
    let (mut bench, first) = looks(guarded(None));
    answers(&mut bench, first, &["ready"], 20);
    prepares(&mut bench, 0, 30);
    prepares(&mut bench, 1, 40);
    let everybody = was_asked("its password guard, the lock program and its own lock");
    assert_eq!(bench.life.lock_checked(), everybody);
    assert_eq!(checks_the_lock(&mut bench, 1_000), Ok(()));
    let says = "`bachctl lock check` asks whether the next lock would work";
    assert_eq!((bench.says(says), bench.notes(says)), (1, 1));
    assert_eq!(bench.life.lock_checked(), LockChecked::NotYet);
    let again = look(&bench);
    answers(&mut bench, again, &["unable no file"], 1_010);
    assert_eq!(bench.life.lock_checked(), LockChecked::NotYet);
    line(&bench, 2).says("guarded 2");
    bench.follow(1_020);
    assert_eq!(bench.life.lock_checked(), LockChecked::NotYet);
    prepares(&mut bench, 3, 1_030);
    assert_eq!(bench.life.lock_checked(), everybody);
    let stands = bench.stands(1_030);
    let cannot = "cannot check a password: no file".to_string();
    assert_eq!(stands.guard, Some(Prepared::Misfits(cannot)));
    assert!(how(&bench, 1_030).starts_with("speaks `guarded 2`"));
    assert_eq!(bench.started(), 4);
}

#[test]
fn a_check_of_the_lock_gives_up_the_questions_that_run_and_begins_anew() {
    let (mut bench, (id, talk)) = looks(own(None));
    assert_eq!(bench.life.lock_checked(), LockChecked::NotYet);
    assert_eq!(checks_the_lock(&mut bench, 20), Ok(()));
    assert_eq!(talk.told(), ["(closed)"]);
    assert!(bench.fake.0.borrow().looks.is_empty());
    assert_eq!(bench.life.lock_checked(), LockChecked::NotYet);
    let how = Ending::Signal(15);
    bench.told(Heard::Ended { id, how }, 30);
    let anew = look(&bench);
    answers(&mut bench, anew, &["ready"], 40);
    assert_eq!(checks_the_lock(&mut bench, 50), Ok(()));
    assert_eq!((bench.ended(), bench.started()), (vec![1], 1));
    bench.tick(3_050);
    let last = look(&bench);
    answers(&mut bench, last, &["ready"], 3_060);
    prepares(&mut bench, 1, 3_070);
    let asked = was_asked("its password guard and its own lock");
    assert_eq!(bench.life.lock_checked(), asked);
}

#[test]
fn a_check_of_the_lock_ends_when_the_session_is_locked_or_the_block_goes() {
    let mut bench = Bench::new(Some(own(None)));
    assert_eq!(checks_the_lock(&mut bench, 10), Ok(()));
    assert_eq!(bench.life.lock_checked(), LockChecked::NotYet);
    bench.asks(20).unwrap();
    let locked = LockChecked::Not(control::LOCK_NOT_CHECKED.to_string());
    assert_eq!(bench.life.lock_checked(), locked);
    let refused = Err(control::LOCK_NOT_CHECKED.to_string());
    assert_eq!(checks_the_lock(&mut bench, 30), refused);
    assert_eq!(bench.says("`bachctl lock check` asks"), 1);

    let mut bench = Bench::new(Some(own(None)));
    assert_eq!(checks_the_lock(&mut bench, 10), Ok(()));
    bench.settings(None, 20);
    let nothing = LockChecked::Not(no_lock());
    assert_eq!(bench.life.lock_checked(), nothing);
    let refused = Err(no_lock());
    assert_eq!(checks_the_lock(&mut bench, 30), refused);
}

#[test]
fn a_check_of_the_lock_waits_until_the_last_lock_is_gone() {
    let mut bench = Bench::new(Some(guarded(None)));
    bench.asks(0).unwrap();
    let talk = line(&bench, 1);
    talk.says("guarded 1");
    bench.follow(5);
    opens(&mut bench, 0, 10);
    assert_eq!(checks_the_lock(&mut bench, 20), Ok(()));
    let before = bench.started();
    assert_eq!(bench.life.lock_checked(), LockChecked::NotYet);
    bench.tick(2_200);
    bench.follow(2_210);
    assert_eq!(bench.started(), before + 1);
    prepares(&mut bench, before, 2_220);
    assert_eq!(bench.life.lock_checked(), LockChecked::NotYet);
    prepares(&mut bench, before + 1, 2_230);
    assert_ne!(bench.life.lock_checked(), LockChecked::NotYet);
}

#[test]
fn a_check_of_the_lock_says_who_could_not_be_asked() {
    let alone = "the lock program checks the password by itself, so Bach cannot ask it beforehand, and wrong passwords and fingers are its own business";
    let ours = "its password guard and its own lock";
    for (fallback, restarts, asked, may_follow) in [
        (false, None, "nobody", "no other lock"),
        (true, None, ours, "Bach's own lock"),
        (true, Some(1), ours, "Bach's own lock"),
        (true, Some(0), ours, "no other lock"),
    ] {
        let mut bench = Bench::new(Some(Lock {
            fallback,
            ..block("my-lock", restarts)
        }));
        assert_eq!(checks_the_lock(&mut bench, 10), Ok(()));
        if fallback {
            prepares(&mut bench, 0, 20);
        }
        let then = format!("if it keeps failing, the settings let {may_follow} take its place");
        let told = format!("{}; {alone}; {then}", told_who_was_asked(asked));
        assert_eq!(bench.life.lock_checked(), LockChecked::Asked(told));
    }
    let mut bench = Bench::new(Some(guarded(None)));
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(10);
    bench.life.heard(&mut bench.server, now);
    assert_eq!(checks_the_lock(&mut bench, 20), Ok(()));
    assert_eq!(bench.life.lock_checked(), was_asked("nobody"));
    let line = bench.stands(20).line();
    assert!(line.contains("degraded: open; "), "{line}");
}

struct Looks(PathBuf);

impl Looks {
    fn new(name: &str) -> Self {
        let name = format!("bach-preparing-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn file(&self) -> PathBuf {
        let user = rustix::process::geteuid().as_raw();
        self.0.join(user.to_string())
    }

    fn dot(&self) -> Option<u8> {
        let bytes = fs::read(self.file()).ok()?;
        assert_eq!(bytes.len(), PICTURE_BYTES);
        bytes.first().copied()
    }
}

impl Drop for Looks {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shown(lock: Lock) -> Lock {
    Lock {
        show_on_login: true,
        ..lock
    }
}

fn gives(bench: &mut Bench, index: usize, dot: u8, ms: u64) {
    let talk = asked(bench, index, ms);
    let picture = sealed(&[dot; PICTURE_BYTES]).unwrap();
    talk.hands("ready", &[&picture]);
    bench.follow(ms);
    assert_eq!(found(bench, ms), checks());
}

fn on_login(bench: &Bench, wanted: Option<&OnLogin>) {
    let begun = Instant::now();
    while bench.life.picture_on_login().as_ref() != wanted {
        assert!(
            begun.elapsed() < Duration::from_secs(20),
            "{:?}",
            bench.life.picture_on_login()
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn the_login_gets_the_picture_of_the_program_that_would_lock_and_loses_it_with_the_setting() {
    for (name, lock) in [("theirs", guarded(None)), ("ours", own(None))] {
        let looks = Looks::new(name);
        let mut bench = Bench::new(None);
        bench.life.shares_looks(looks.0.clone());
        bench.settings(Some(shown(lock.clone())), 10);
        gives(&mut bench, 0, 7, 20);
        on_login(&bench, Some(&OnLogin::Shown));
        assert_eq!(looks.dot(), Some(7));
        if name == "theirs" {
            gives(&mut bench, 1, 8, 30);
            on_login(&bench, Some(&OnLogin::Shown));
            assert_eq!(looks.dot(), Some(7));
        }
        bench.settings(Some(lock), 40);
        on_login(&bench, None);
        assert_eq!(looks.dot(), None);
    }
}

#[test]
fn a_picture_counts_only_when_it_comes_with_ready_and_the_person_wants_it() {
    let looks = Looks::new("ready");
    let mut bench = Bench::new(None);
    bench.life.shares_looks(looks.0.clone());
    fs::write(looks.file(), [1; PICTURE_BYTES]).unwrap();
    bench.settings(Some(shown(own(None))), 30);
    let talk = asked(&mut bench, 0, 40);
    let picture = sealed(&[9; PICTURE_BYTES]).unwrap();
    talk.hands("trouble the picture is missing", &[&picture]);
    talk.says("ready");
    bench.follow(50);
    let why = "Bach's own lock gave none".to_string();
    on_login(&bench, Some(&OnLogin::Lacks(why)));
    assert_eq!(looks.dot(), None);
}

fn until_it_is_written(bench: &Bench) {
    let begun = Instant::now();
    while bench.life.lock_checked() == LockChecked::NotYet {
        assert!(begun.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn without_the_setting_the_login_gets_the_colours_and_nothing_of_the_picture() {
    let looks = Looks::new("colours");
    let mut bench = Bench::new(None);
    bench.life.shares_looks(looks.0.clone());
    let same = Some(own(None));
    let only_colours = |dot| [vec![0; PICTURE_BYTES - 9], vec![dot; 9]].concat();
    fs::write(looks.file(), [1; PICTURE_BYTES]).unwrap();
    bench.settings(same.clone(), 10);
    until_it_is_gone(&looks.file());
    gives(&mut bench, 0, 7, 20);
    until_it_is_written(&bench);
    assert_eq!(fs::read(looks.file()).unwrap(), only_colours(7));
    assert_eq!(bench.life.picture_on_login(), None);
    bench.settings(same, 30);
    assert_eq!(bench.started(), 1, "the same settings ask nobody again");
    assert_eq!(fs::read(looks.file()).unwrap(), only_colours(7));
    bench.asks(40).unwrap();
    bench.settings(Some(own(None)), 50);
    on_login(&bench, None);
    assert_eq!(fs::read(looks.file()).unwrap(), only_colours(7));
    bench.settings(None, 60);
    until_it_is_gone(&looks.file());
}

fn until_it_is_gone(file: &Path) {
    let begun = Instant::now();
    while file.exists() {
        assert!(begun.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_saved_theme_has_the_lock_prepare_again_at_once_but_never_while_it_is_locked() {
    let mut bench = Bench::new(None);
    bench.settings(Some(own(None)), 10);
    prepares(&mut bench, 0, 20);
    let now = bench.later(30);
    bench.life.lock_looks_changed(&mut bench.server, now);
    bench.follow(30);
    prepares(&mut bench, 1, 40);
    assert_eq!(bench.started(), 2);
    bench.asks(50).unwrap();
    let started = bench.started();
    let now = bench.later(60);
    bench.life.lock_looks_changed(&mut bench.server, now);
    assert!(bench.server.locked());
    assert_eq!(bench.started(), started, "nobody prepares at the lock");
}

#[test]
fn a_lock_program_that_fails_to_prepare_takes_its_picture_with_it() {
    type Fails = fn(&mut Bench, &End);
    let ways: [(&str, Fails); 4] = [
        ("could not start: gone", |bench, _| {
            let why = "gone".to_string();
            bench.told(Heard::Failed { id: 3, why }, 50);
        }),
        ("speaks `guarded 2`", |bench, talk| {
            talk.says("guarded 2");
            bench.follow(50);
        }),
        ("closed its line", |bench, _| {
            bench.told(Heard::Started { id: 3, pid: 9 }, 40);
            bench.fake.0.borrow_mut().started[2].handed = None;
        }),
        ("was not ready within 10 s", |bench, talk| {
            bench.told(Heard::Started { id: 3, pid: 9 }, 40);
            talk.says("guarded 1");
            bench.follow(50);
            bench.tick(60_000);
        }),
    ];
    for (index, (says, fails)) in ways.into_iter().enumerate() {
        let looks = Looks::new(&format!("fails-{index}"));
        let mut bench = Bench::new(None);
        bench.life.shares_looks(looks.0.clone());
        bench.settings(Some(shown(guarded(None))), 10);
        gives(&mut bench, 0, 7, 20);
        gives(&mut bench, 1, 8, 30);
        on_login(&bench, Some(&OnLogin::Shown));
        assert_eq!(looks.dot(), Some(7));
        assert_eq!(checks_the_lock(&mut bench, 40), Ok(()));
        let talk = line(&bench, 2);
        fails(&mut bench, &talk);
        drop(talk);
        bench.follow(60_010);
        let begun = Instant::now();
        let why = loop {
            match bench.life.picture_on_login() {
                Some(OnLogin::Lacks(why)) => break why,
                other => assert!(begun.elapsed() < Duration::from_secs(20), "{other:?}"),
            }
        };
        assert_eq!(looks.dot(), None);
        assert!(
            why.starts_with("the lock program ") && why.contains(says),
            "{why}"
        );
    }
}

#[test]
fn a_picture_that_cannot_be_removed_is_told_also_without_a_lock_block() {
    let looks = Looks::new("stays");
    let mut bench = Bench::new(None);
    bench.life.shares_looks(looks.0.clone());
    bench.settings(Some(shown(own(None))), 10);
    fs::create_dir(looks.file()).unwrap();
    bench.settings(None, 20);
    let begun = Instant::now();
    let why = loop {
        match bench.life.picture_on_login() {
            Some(OnLogin::Stays(why)) if why.contains("cannot be removed") => break why,
            other => assert!(begun.elapsed() < Duration::from_secs(20), "{other:?}"),
        }
    };
    assert_eq!(bench.life.lock_status(bench.later(20)), None);
    assert!(bench.life.stop(&mut bench.server).is_some());
    let said = bench.life.said().join("\n");
    assert!(said.contains(&why), "{said}");
    assert!(!bench.life.lock_noted().join("\n").contains(&why));
}

#[test]
fn a_picture_that_waits_is_gone_after_a_no_and_a_mistake_in_the_file() {
    let looks = Looks::new("no");
    let mut bench = Bench::new(None);
    let (give, held) = channel::<Work>();
    let holds = move |work| give.send(work).map_err(|_| io::Error::other("gone"));
    bench
        .life
        .shares_looks_with(looks.0.clone(), Box::new(holds), on_a_thread());
    let file = looks.0.join("config.kdl");
    let saves = |bench: &mut Bench, wants: &str, ms: u64| {
        fs::write(
            &file,
            format!("version 1\nlock {{ show-on-login {wants} }}\n"),
        )
        .unwrap();
        let saved = bach_file::read(&file).unwrap().unwrap();
        let Ok(settings) = bach_config::read(&saved) else {
            return false;
        };
        bench.reads(&settings.lock, ms);
        true
    };
    assert!(saves(&mut bench, "yes", 10));
    gives(&mut bench, 0, 7, 20);
    assert_eq!(checks_the_lock(&mut bench, 30), Ok(()));
    gives(&mut bench, 1, 8, 40);
    assert_eq!(bench.life.lock_checked(), LockChecked::NotYet);
    assert!(saves(&mut bench, "no", 50));
    assert!(!saves(&mut bench, "maybe", 60));
    gives(&mut bench, 2, 9, 70);
    let stays = bench.life.picture_on_login();
    assert!(matches!(stays, Some(OnLogin::Stays(_))), "{stays:?}");
    let work = held.recv().unwrap();
    fs::write(looks.file(), [1; PICTURE_BYTES]).unwrap();
    let writes = std::thread::spawn(work);
    on_login(&bench, None);
    assert_eq!(looks.dot(), Some(0));
    drop(bench);
    writes.join().unwrap();
    assert_eq!(looks.dot(), Some(0));
}

#[test]
fn a_picture_goes_when_the_starter_goes() {
    let why = "Bach can start no lock program any more".to_string();
    for prepares in [false, true] {
        let looks = Looks::new(&format!("starter-{prepares}"));
        let mut bench = Bench::new(None);
        bench.life.shares_looks(looks.0.clone());
        bench.settings(Some(shown(own(None))), 10);
        gives(&mut bench, 0, 7, 20);
        on_login(&bench, Some(&OnLogin::Shown));
        if prepares {
            assert_eq!(checks_the_lock(&mut bench, 30), Ok(()));
            assert_eq!(bench.started(), 2);
        }
        bench.fake.0.borrow_mut().gone = true;
        let now = bench.later(40);
        bench.life.heard(&mut bench.server, now);
        on_login(&bench, Some(&OnLogin::Lacks(why.clone())));
        assert_eq!(looks.dot(), None);
    }
}

#[test]
fn saved_settings_ask_again_for_a_picture_that_could_not_be_shared() {
    let looks = Looks::new("again");
    let mut bench = Bench::new(None);
    let mut fails = true;
    let begins = move |work: Work| match std::mem::take(&mut fails) {
        true => Err(io::Error::other("no room")),
        false => {
            std::thread::spawn(work);
            Ok(())
        }
    };
    bench
        .life
        .shares_looks_with(looks.0.clone(), Box::new(begins), on_a_thread());
    let same = Some(shown(own(None)));
    bench.settings(same.clone(), 10);
    fs::remove_dir(&looks.0).unwrap();
    gives(&mut bench, 0, 7, 20);
    let Some(OnLogin::Stays(why)) = bench.life.picture_on_login() else {
        panic!("nobody says that no thread started");
    };
    assert!(why.contains("no room"), "{why}");
    bench.settings(same.clone(), 30);
    gives(&mut bench, 1, 8, 40);
    let begun = Instant::now();
    while bench.life.lock_checked() == LockChecked::NotYet {
        assert!(begun.elapsed() < Duration::from_secs(20));
    }
    let found = bench.life.picture_on_login();
    assert!(matches!(found, Some(OnLogin::Lacks(_))), "{found:?}");
    fs::create_dir(&looks.0).unwrap();
    bench.settings(same.clone(), 50);
    gives(&mut bench, 2, 9, 60);
    on_login(&bench, Some(&OnLogin::Shown));
    assert_eq!(looks.dot(), Some(9));
    bench.settings(same, 70);
    assert_eq!(bench.started(), 3);
}

#[test]
fn the_places_of_the_monitors_are_shared_only_with_the_setting() {
    let looks = Looks::new("monitors");
    let file = looks.file().with_extension("monitors");
    let mut bench = Bench::new(None);
    bench.life.shares_looks(looks.0.clone());
    bench.settings(Some(own(None)), 10);
    bench.life.monitors_stand("first".to_string());
    until_it_holds(&file, None);
    bench.settings(Some(shown(own(None))), 20);
    until_it_holds(&file, Some("first"));
    bench.life.monitors_stand("second".to_string());
    until_it_holds(&file, Some("second"));
    gives(&mut bench, 1, 7, 30);
    on_login(&bench, Some(&OnLogin::Shown));
    assert_eq!(looks.dot(), Some(7));
    bench.settings(None, 40);
    until_it_holds(&file, None);
    on_login(&bench, None);
    fs::create_dir(&file).unwrap();
    bench.settings(Some(own(None)), 50);
    let stays = monitors_on_login(
        &bench,
        |found| matches!(found, Some(OnLogin::Stays(why)) if why.contains("cannot be removed")),
    );
    let line = stays.unwrap().line_on_monitors().unwrap().says();
    assert!(line.contains("earlier places of the monitors"), "{line}");
    assert!(line.contains(".monitors"), "{line}");
    on_login(&bench, None);
}

fn monitors_on_login(bench: &Bench, holds: fn(&Option<OnLogin>) -> bool) -> Option<OnLogin> {
    let begun = Instant::now();
    loop {
        let found = bench.life.monitors_on_login();
        if holds(&found) {
            return found;
        }
        assert!(begun.elapsed() < Duration::from_secs(20), "{found:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_save_of_other_settings_writes_the_places_only_when_they_are_not_there() {
    let looks = Looks::new("monitors-again");
    let file = looks.file().with_extension("monitors");
    let mut bench = Bench::new(None);
    let mut fails = true;
    let begins = move |work: Work| match std::mem::take(&mut fails) {
        true => Err(io::Error::other("no room")),
        false => {
            std::thread::spawn(work);
            Ok(())
        }
    };
    let at = looks.0.clone();
    bench
        .life
        .shares_looks_with(at, on_a_thread(), Box::new(begins));
    bench.settings(Some(shown(own(None))), 10);
    gives(&mut bench, 0, 7, 20);
    on_login(&bench, Some(&OnLogin::Shown));
    bench.life.monitors_stand("first".to_string());
    let found = bench.life.monitors_on_login();
    assert!(matches!(found, Some(OnLogin::Stays(_))), "{found:?}");
    bench.settings(Some(shown(own(None))), 30);
    monitors_on_login(&bench, |found| *found == Some(OnLogin::Shown));
    assert_eq!(fs::read_to_string(&file).unwrap(), "first");
    fs::write(&file, "untouched").unwrap();
    bench.settings(Some(shown(own(None))), 40);
    assert_eq!(bench.life.monitors_on_login(), Some(OnLogin::Shown));
    assert_eq!(fs::read_to_string(&file).unwrap(), "untouched");
}

#[test]
fn a_check_of_the_lock_waits_for_the_places_of_the_monitors_too() {
    let looks = Looks::new("monitors-wait");
    let (give, held) = channel::<Work>();
    let holds = move |work| give.send(work).map_err(|_| io::Error::other("gone"));
    let mut bench = Bench::new(None);
    let at = looks.0.clone();
    bench
        .life
        .shares_looks_with(at, on_a_thread(), Box::new(holds));
    bench.settings(Some(shown(own(None))), 10);
    bench.life.monitors_stand("first".to_string());
    gives(&mut bench, 0, 7, 20);
    on_login(&bench, Some(&OnLogin::Shown));
    assert_eq!(bench.life.lock_checked(), LockChecked::NotYet);
    std::thread::spawn(held.recv().unwrap());
    monitors_on_login(&bench, |found| *found == Some(OnLogin::Shown));
    assert_ne!(bench.life.lock_checked(), LockChecked::NotYet);
}

fn until_it_holds(file: &Path, wanted: Option<&str>) {
    let begun = Instant::now();
    while fs::read_to_string(file).ok().as_deref() != wanted {
        assert!(begun.elapsed() < Duration::from_secs(20), "{wanted:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

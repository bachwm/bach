use std::fs::{self, File};
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bach_config::Settings;
use bach_config::login::{Login, OWN_LOGIN};
use bach_model::{Glance, LoginEnd, REASON_SHOWN_MS, SHOWS_WITHIN_MS};

use super::Server;
use super::guards::{End, line_of};
use super::life::looks::PICTURE_BYTES;
use super::life::{Greeting, Power, Undone};
use super::lives::{Fake, line};
use super::lockers::EMERGENCY;
use super::locking::{LOCKED, Locker, lit, locking, spot};
use super::wire::hears_all;
use crate::starter::{Ending, GUARD, HandedAs, Heard, Own};

const THEIRS: &str = "my-login";
const TOLD: &str = "login remembers /usr/lib/bach/bach-guard";
const SILENT: u64 = 15_000;
const SLEPT: &str = "the computer slept: the login begins anew";

struct Bench {
    server: Server,
    greeting: Greeting<Fake>,
    fake: Fake,
    at: Instant,
    said: Vec<String>,
    noted: Vec<String>,
    settled: usize,
}

struct Pair {
    guard: End,
    talk: End,
    locker: Locker,
    to_guard: End,
    from_program: End,
}

fn theirs() -> Login {
    Login {
        program: line(THEIRS),
        ..Login::default()
    }
}

impl Bench {
    fn new(login: &Login) -> Bench {
        let mut server = locking();
        server.keyboard(None);
        let fake = Fake::default();
        let at = Instant::now();
        let guard = Path::new("/usr/lib/bach/bach-guard");
        let greeting = Greeting::new(Some(fake.clone()), login, guard, &mut server, at);
        let mut bench = Bench {
            server,
            greeting,
            fake,
            at,
            said: Vec::new(),
            noted: Vec::new(),
            settled: 0,
        };
        bench.tick(0);
        bench
    }

    fn later(&self, ms: u64) -> Instant {
        self.at + Duration::from_millis(ms)
    }

    fn settles(&mut self, ms: u64) {
        let now = self.later(ms);
        loop {
            let id = self.fake.0.borrow().ended.get(self.settled).copied();
            let Some(id) = id else { break };
            self.settled += 1;
            let how = Ending::Signal(15);
            self.fake.tells(Heard::Ended { id, how });
            self.greeting.heard(&mut self.server, now);
        }
        self.said.extend(self.greeting.said());
        self.noted.extend(self.greeting.noted());
        assert!(self.server.locked(), "a login is never open: {ms}");
    }

    fn tick(&mut self, ms: u64) {
        let now = self.later(ms);
        self.greeting.tick(&mut self.server, now);
        self.settles(ms);
    }

    fn follow(&mut self, ms: u64) {
        hears_all(&mut self.server);
        let now = self.later(ms);
        self.greeting.follow(&mut self.server, now);
        self.settles(ms);
    }

    fn told(&mut self, told: Heard, ms: u64) {
        if let Heard::Ended { id, .. } | Heard::Failed { id, .. } = told {
            assert!(!self.fake.0.borrow().ended.contains(&id));
        }
        self.fake.tells(told);
        let now = self.later(ms);
        self.greeting.heard(&mut self.server, now);
        self.settles(ms);
    }

    fn told_late(&mut self, id: u64, ms: u64) {
        let how = Ending::Signal(15);
        self.fake.tells(Heard::Ended { id, how });
        let now = self.later(ms);
        self.greeting.heard(&mut self.server, now);
    }

    fn runs(&mut self, index: usize, ms: u64) {
        let id = index as u64 + 1;
        self.told(Heard::Started { id, pid: 7 }, ms);
    }

    fn started(&self) -> Vec<String> {
        let seen = self.fake.0.borrow();
        let started = seen.started.iter();
        started.map(|started| started.program.clone()).collect()
    }

    fn ended(&self) -> Vec<u64> {
        self.fake.0.borrow().ended.clone()
    }

    fn guard(&mut self, index: usize, ms: u64) -> End {
        assert_eq!(self.started()[index], GUARD);
        self.runs(index, ms);
        let guard = line_of(&self.fake, index);
        guard.says("here");
        self.follow(ms);
        assert_eq!(guard.told(), [TOLD]);
        guard
    }

    fn joins(&mut self, guard: End, index: usize, number: u64, ms: u64) -> Pair {
        self.runs(index, ms);
        let talk = line_of(&self.fake, index);
        talk.says("login 1");
        self.follow(ms);
        let (said, handles) = talk.hears().unwrap();
        assert_eq!(said, "start");
        let [wayland, to_guard]: [OwnedFd; 2] = handles.try_into().unwrap();
        let (said, handles) = guard.hears().unwrap();
        assert_eq!(said, format!("program {number}"));
        let [from_program]: [OwnedFd; 1] = handles.try_into().unwrap();
        assert_eq!(self.server.glance(), Glance::Nothing);
        let stream = UnixStream::from(wayland);
        let mut locker = Locker::over(&mut self.server, stream, "greetings-program");
        self.follow(ms);
        self.server.lock_shown();
        assert_eq!(locker.told(&mut self.server), [LOCKED]);
        locker.shows(&mut self.server);
        assert_eq!(self.server.glance(), Glance::Login);
        self.follow(ms);
        Pair {
            guard,
            talk,
            locker,
            to_guard: End(to_guard),
            from_program: End(from_program),
        }
    }

    fn greets(login: &Login) -> (Bench, Pair) {
        let mut bench = Bench::new(login);
        let guard = bench.guard(0, 10);
        let pair = bench.joins(guard, 1, 1, 10);
        (bench, pair)
    }

    fn says(&self, part: &str) -> usize {
        self.said.iter().filter(|line| line.contains(part)).count()
    }

    fn has_ended(&self) -> Option<LoginEnd> {
        self.greeting.has_ended()
    }
}

#[test]
fn the_guard_and_bach_s_own_login_start_and_only_the_guard_ends_it_with_a_session() {
    let (mut bench, pair) = Bench::greets(&Login::default());
    assert_eq!(bench.started(), [GUARD, OWN_LOGIN]);
    {
        let seen = bench.fake.0.borrow();
        let [guard, program] = &seen.started[..] else {
            panic!("started {}", seen.started.len());
        };
        assert!(guard.bound && guard.env.is_empty());
        assert!(program.bound && program.own == Some(Own::Login));
        let told = ("BACH_LOGIN_CONTRACT".to_string(), "login 1".to_string());
        assert_eq!(program.env, [told]);
        for name in ["WAYLAND_DISPLAY", "WAYLAND_DEBUG", "GREETD_SOCK"] {
            assert!(program.without.iter().any(|without| without == name));
        }
    }
    pair.to_guard.says("name 1 kim");
    assert_eq!(pair.from_program.told(), ["name 1 kim"]);
    pair.from_program.says("checking");
    assert_eq!(pair.to_guard.told(), ["checking"]);
    assert_eq!(bench.has_ended(), None);
    pair.guard.says("started");
    bench.follow(20);
    assert_eq!(bench.has_ended(), Some(LoginEnd::SessionStarts));
    assert_eq!(bench.greeting.due(), None);
    assert!(pair.talk.is_closed() && pair.guard.is_closed());
    assert_eq!(bench.started().len(), 2);
    assert_eq!(bench.says("greetd starts the session"), 1);
}

#[test]
fn the_guard_is_that_of_the_login_and_a_file_can_name_the_program_and_hide_the_name() {
    let login = Login {
        shows_last_name: false,
        ..theirs()
    };
    let mut bench = Bench::new(&login);
    assert_eq!(bench.started(), [GUARD, THEIRS]);
    {
        let seen = bench.fake.0.borrow();
        assert_eq!(seen.started[1].args, ["--quick"]);
        let handed = |index: usize| seen.started[index].handed.as_ref().unwrap().0.clone();
        assert_eq!(handed(0), HandedAs::Argument("--login".to_string()));
        assert_eq!(handed(1), HandedAs::Variable("BACH_LOGIN_LINE".to_string()));
    }
    let guard = line_of(&bench.fake, 0);
    guard.says("here");
    bench.follow(0);
    assert_eq!(guard.told(), ["login forgets /usr/lib/bach/bach-guard"]);
    let shown = "starting the login program `my-login`".to_string();
    assert!(bench.said.contains(&shown));
    assert!(!bench.noted.iter().any(|line| line.contains(THEIRS)));
}

#[test]
fn a_program_that_is_ready_before_the_guard_waits_for_it() {
    let mut bench = Bench::new(&Login::default());
    bench.runs(1, 5);
    let talk = line_of(&bench.fake, 1);
    talk.says("login 1");
    bench.follow(5);
    assert_eq!(talk.told(), ["start"]);
    let guard = line_of(&bench.fake, 0);
    assert!(guard.told().is_empty());
    guard.says("here");
    bench.follow(10);
    assert_eq!(guard.told(), [TOLD, "program 1"]);
}

#[test]
fn a_program_that_ends_before_the_guard_is_there_is_never_told_to_it() {
    let mut bench = Bench::new(&Login::default());
    bench.runs(1, 5);
    let talk = line_of(&bench.fake, 1);
    talk.says("login 1");
    bench.follow(5);
    assert_eq!(talk.told(), ["start"]);
    let now = bench.later(6);
    bench.greeting.sleeps(&mut bench.server, now);
    bench.settles(6);
    let guard = bench.guard(0, 10);
    let now = bench.later(12_000);
    bench.greeting.woke(&mut bench.server, now);
    bench.settles(12_000);
    assert!(guard.told().is_empty());
    bench.joins(guard, 2, 2, 12_010);
}

#[test]
fn a_program_that_fails_comes_once_more_and_then_bach_s_own_with_the_same_guard() {
    let (mut bench, pair) = Bench::greets(&theirs());
    let how = Ending::Code(1);
    bench.told(Heard::Ended { id: 2, how }, 20);
    assert_eq!(bench.started(), [GUARD, THEIRS, THEIRS]);
    drop(pair.locker);
    let second = bench.joins(pair.guard, 2, 2, 30);
    second.talk.says("nonsense");
    bench.follow(40);
    assert_eq!(bench.started().len(), 3);
    assert_eq!(bench.server.glance(), Glance::Nothing);
    assert_eq!(bench.says("is started again in 1 s"), 1);
    bench.tick(1_039);
    assert_eq!(bench.started().len(), 3);
    bench.tick(1_040);
    assert_eq!(bench.started(), [GUARD, THEIRS, THEIRS, OWN_LOGIN]);
    assert_eq!(bench.has_ended(), None);
}

#[test]
fn a_program_that_does_not_fit_gives_way_at_once() {
    let mut bench = Bench::new(&theirs());
    bench.runs(1, 0);
    let talk = line_of(&bench.fake, 1);
    talk.says("login 2");
    bench.follow(10);
    assert_eq!(talk.told(), ["refused login 1", "(closed)"]);
    assert_eq!(bench.started(), [GUARD, THEIRS, OWN_LOGIN]);
    let mut bench = Bench::new(&theirs());
    bench.runs(1, 0);
    bench.tick(1_999);
    assert_eq!(bench.started().len(), 2);
    bench.tick(2_000);
    assert_eq!(bench.started(), [GUARD, THEIRS, OWN_LOGIN]);
    let mut bench = Bench::new(&theirs());
    let why = "no such file".to_string();
    bench.told(Heard::Failed { id: 2, why }, 10);
    assert_eq!(bench.started(), [GUARD, THEIRS, OWN_LOGIN]);
}

#[test]
fn a_program_that_opens_or_gives_the_screens_back_or_hangs_up_is_let_go() {
    let (mut bench, mut pair) = Bench::greets(&Login::default());
    pair.locker.unlocks(&mut bench.server);
    bench.follow(20);
    assert_eq!(bench.says("which no login does"), 1);
    assert_eq!(bench.started(), [GUARD, OWN_LOGIN, OWN_LOGIN]);
    let mut pair = bench.joins(pair.guard, 2, 2, 30);
    pair.locker.gives_the_lock_back();
    bench.follow(40);
    bench.tick(1_040);
    assert_eq!(bench.started().len(), 4);
    let pair = bench.joins(pair.guard, 3, 3, 1_050);
    drop(pair.locker);
    bench.follow(1_060);
    assert_eq!(bench.says("closed its connection"), 2);
    assert_eq!(bench.has_ended(), None);
}

#[test]
fn one_that_shows_nothing_for_half_a_minute_is_replaced_but_not_while_all_is_dark() {
    let mut bench = Bench::new(&Login::default());
    let guard = bench.guard(0, 0);
    bench.runs(1, 0);
    let talk = line_of(&bench.fake, 1);
    talk.says("login 1");
    bench.follow(0);
    let says_well = |bench: &mut Bench, ms: u64| {
        guard.says("well");
        talk.says("well");
        bench.follow(ms);
        bench.tick(ms);
    };
    let dark = |bench: &mut Bench| {
        bench.server.screens_and_outputs(Some(&[]), Some(&[]));
    };
    dark(&mut bench);
    for at in 1..=10 {
        says_well(&mut bench, at * 10_000);
    }
    let lit = (&[spot()], &[lit()]);
    bench.server.screens_and_outputs(Some(lit.0), Some(lit.1));
    says_well(&mut bench, 100_000);
    says_well(&mut bench, 110_000);
    says_well(&mut bench, 120_000);
    says_well(&mut bench, 100_000 + SHOWS_WITHIN_MS - 1);
    assert_eq!(bench.started().len(), 2);
    says_well(&mut bench, 100_000 + SHOWS_WITHIN_MS);
    assert_eq!(bench.started(), [GUARD, OWN_LOGIN, OWN_LOGIN]);
}

#[test]
fn a_guard_that_goes_takes_the_program_along_and_both_come_back() {
    for how in ["ends", "is silent", "breaks the form", "cannot start"] {
        let mut bench = Bench::new(&Login::default());
        let at = match how {
            "cannot start" => {
                let why = "no such file".to_string();
                bench.told(Heard::Failed { id: 1, why }, 10);
                10
            }
            "ends" => {
                let _guard = bench.guard(0, 0);
                let how = Ending::Signal(9);
                bench.told(Heard::Ended { id: 1, how }, 10);
                10
            }
            "is silent" => {
                let _guard = bench.guard(0, 0);
                bench.tick(SILENT - 1);
                assert_eq!(bench.started().len(), 2);
                bench.tick(SILENT);
                SILENT
            }
            _ => {
                bench.guard(0, 0).says("yes password 1 0");
                bench.follow(10);
                10
            }
        };
        let both = [GUARD, OWN_LOGIN, GUARD, OWN_LOGIN];
        assert_eq!(bench.started(), both, "{how}");
        let starts = usize::from(how == "cannot start");
        assert_eq!(bench.says("the guard of the login "), 2 - 2 * starts);
        assert_eq!(bench.says("guard of the login: no such file"), starts);
        assert!(!bench.noted.iter().any(|line| line.contains("no such file")));
        bench.guard(2, at + 10);
        assert_eq!(bench.has_ended(), None);
    }
}

#[test]
fn a_new_pair_waits_until_the_one_before_is_gone_but_not_for_ever() {
    let (mut bench, pair) = Bench::greets(&Login::default());
    pair.guard.says("nonsense");
    bench.settled = 2;
    bench.follow(20);
    assert_eq!(bench.ended(), [1, 2]);
    assert_eq!(bench.started().len(), 2);
    bench.told_late(2, 30);
    assert_eq!(bench.started().len(), 2);
    bench.told_late(1, 40);
    assert_eq!(bench.started().len(), 4);
    let (mut bench, pair) = Bench::greets(&Login::default());
    pair.guard.says("nonsense");
    bench.settled = 2;
    bench.follow(20);
    assert_eq!(bench.greeting.due(), Some(bench.later(3_020)));
    bench.tick(3_019);
    assert_eq!(bench.started().len(), 2);
    bench.tick(3_020);
    assert_eq!(bench.started().len(), 4);
}

#[test]
fn five_failures_and_the_emergency_key_give_the_login_up() {
    let mut bench = Bench::new(&Login::default());
    let guard = bench.guard(0, 0);
    for id in 2..=6 {
        assert_eq!(bench.has_ended(), None);
        assert_eq!(bench.started().len(), usize::try_from(id).unwrap());
        let at = (id - 2) * 8_000;
        guard.says("well");
        let how = Ending::Code(1);
        bench.told(Heard::Ended { id, how }, at);
        bench.tick(at + 7_999);
    }
    assert_eq!(bench.has_ended(), Some(LoginEnd::GaveUp));
    let (mut bench, pair) = Bench::greets(&Login::default());
    for code in EMERGENCY {
        bench.server.key(code, true);
    }
    bench.follow(20);
    assert_eq!(bench.has_ended(), Some(LoginEnd::GaveUp));
    assert!(pair.talk.is_closed() && pair.guard.is_closed());
}

#[test]
fn a_reason_why_nobody_can_log_in_stands_for_ten_seconds_and_a_greetd_that_is_gone_ends_at_once() {
    let (mut bench, pair) = Bench::greets(&Login::default());
    pair.guard.says("unable the list of sessions is empty");
    bench.follow(20);
    assert_eq!(
        bench.says("nobody can log in here: the list of sessions"),
        1
    );
    assert!(!bench.noted.iter().any(|line| line.contains("the list")));
    bench.tick(20 + REASON_SHOWN_MS - 1);
    assert_eq!(bench.has_ended(), None);
    assert!(!pair.talk.told().contains(&"(closed)".to_string()));
    bench.tick(20 + REASON_SHOWN_MS);
    assert_eq!(bench.has_ended(), Some(LoginEnd::GaveUp));
    let (mut bench, pair) = Bench::greets(&Login::default());
    pair.guard
        .says("failed greetd is gone: it closed the connection");
    bench.follow(20);
    assert_eq!(bench.has_ended(), Some(LoginEnd::Failed));
}

#[test]
fn a_sleep_ends_the_program_and_a_new_one_comes_after_it_from_whomever_the_sleep_is_told() {
    let (mut bench, pair) = Bench::greets(&Login::default());
    let now = bench.later(20);
    bench.greeting.sleeps(&mut bench.server, now);
    bench.settles(20);
    assert!(pair.talk.is_closed());
    assert_eq!(bench.server.glance(), Glance::Nothing);
    bench.tick(10_000);
    assert_eq!(bench.started().len(), 2);
    let now = bench.later(12_000);
    bench.greeting.woke(&mut bench.server, now);
    bench.settles(12_000);
    assert_eq!(bench.started(), [GUARD, OWN_LOGIN, OWN_LOGIN]);
    let second = bench.joins(pair.guard, 2, 2, 12_010);
    second.guard.says("slept 1");
    bench.follow(12_020);
    assert_eq!(bench.started().len(), 3);
    assert_eq!(bench.says(SLEPT), 0);
    second.guard.says("slept 2");
    bench.follow(12_030);
    assert_eq!(bench.started().len(), 4);
    assert_eq!(bench.says(SLEPT), 1);
    assert_eq!(bench.has_ended(), None);
}

#[test]
fn a_word_about_an_earlier_program_changes_nothing_and_one_about_this_one_ends_it() {
    let (mut bench, pair) = Bench::greets(&Login::default());
    pair.guard
        .says("broken 7 it sent a message in the wrong form");
    bench.follow(20);
    assert_eq!(bench.started().len(), 2);
    pair.guard.says("broken 1 it sent kim instead of a number");
    bench.follow(30);
    assert_eq!(bench.started(), [GUARD, OWN_LOGIN, OWN_LOGIN]);
    let says = "the login program broke its contract with the guard";
    let whole = format!("{says} (it sent kim instead of a number)");
    assert_eq!(bench.says(&whole), 1);
    assert!(bench.noted.iter().any(|line| line == says));
    assert!(!bench.noted.iter().any(|line| line.contains("kim")));
}

#[test]
fn a_word_of_the_lock_s_guard_or_of_nobody_ends_the_guard_and_no_session_starts() {
    for words in [
        "yes password 1 0",
        "yes password 1 1",
        "note 1 2 waiting",
        "started ",
        "started 1",
        "Started",
        "slept",
        "slept 01",
        "unable",
        "unable  ",
        "failed",
        "broken 1",
        "here",
    ] {
        let (mut bench, pair) = Bench::greets(&Login::default());
        pair.guard.says(words);
        pair.guard.says("started");
        bench.follow(20);
        assert_eq!(bench.has_ended(), None, "{words}");
        assert_eq!(bench.says("sent a message of the wrong form"), 1, "{words}");
        assert_eq!(bench.ended(), [1, 2], "{words}");
        assert!(pair.guard.is_closed() && pair.talk.is_closed(), "{words}");
    }
}

#[test]
fn the_three_buttons_are_passed_on_and_no_other_word_is() {
    let (mut bench, pair) = Bench::greets(&theirs());
    for (word, power) in [
        ("power sleep", Power::Sleep),
        ("power restart", Power::Restart),
        ("power off", Power::Off),
    ] {
        pair.talk.says(word);
        bench.follow(20);
        assert_eq!(bench.greeting.power_asked(), Some(power));
        assert_eq!(bench.greeting.power_asked(), None);
        bench.greeting.power_answered(Ok(()));
    }
    assert_eq!(pair.talk.told(), [""; 0]);
    pair.talk.says("power on");
    bench.follow(30);
    assert_eq!(bench.greeting.power_asked(), None);
    assert_eq!(bench.started().len(), 3);
}

#[test]
fn a_button_pressed_while_logind_is_asked_for_another_is_told_that_nothing_came_of_it() {
    let (mut bench, pair) = Bench::greets(&theirs());
    pair.talk.says("power sleep");
    pair.talk.says("power off");
    bench.follow(20);
    assert_eq!(pair.talk.told(), ["power-failed off"]);
    assert_eq!(bench.greeting.power_asked(), Some(Power::Sleep));
    pair.talk.says("power restart");
    pair.talk.says("power sleep");
    bench.follow(20);
    assert_eq!(pair.talk.told(), ["power-failed restart"]);
    assert_eq!(bench.greeting.power_asked(), None);
    let refused = Undone::Refused("kim is logged in".to_string());
    bench.greeting.power_answered(Err(refused));
    assert_eq!(pair.talk.told(), ["power-failed sleep"]);
    pair.talk.says("power restart");
    bench.follow(20);
    assert_eq!(bench.says("nothing came of a sleep: kim is logged in"), 1);
    let nothing = "nothing came of a sleep".to_string();
    assert!(bench.noted.contains(&nothing));
    assert!(!bench.noted.iter().any(|note| note.contains("kim")));
    assert_eq!(bench.greeting.power_asked(), Some(Power::Restart));
    let unsure = Undone::Unsure("no answer".to_string());
    bench.greeting.power_answered(Err(unsure));
    assert_eq!(pair.talk.told(), ["power-unsure restart"]);
}

#[test]
fn what_came_of_a_button_is_told_only_to_the_program_that_asked() {
    for asks_again in [false, true] {
        let (mut bench, first) = Bench::greets(&theirs());
        first.talk.says("power off");
        bench.follow(20);
        assert_eq!(bench.greeting.power_asked(), Some(Power::Off));
        let how = Ending::Code(1);
        bench.told(Heard::Ended { id: 2, how }, 30);
        drop(first.locker);
        let second = bench.joins(first.guard, 2, 2, 40);
        if asks_again {
            second.talk.says("power off");
            bench.follow(50);
            assert_eq!(bench.greeting.power_asked(), None);
        }
        let refused = Undone::Refused("no".to_string());
        bench.greeting.power_answered(Err(refused));
        let told: &[&str] = if asks_again {
            &["power-failed off"]
        } else {
            &[]
        };
        assert_eq!(second.talk.told(), told);
    }
}

#[test]
fn a_program_that_is_there_when_bach_finds_a_sleep_goes_because_of_it_and_bach_says_so_once() {
    let (mut bench, first) = Bench::greets(&Login::default());
    let now = bench.later(12_000);
    bench.greeting.woke(&mut bench.server, now);
    first.guard.says("slept 1");
    bench.follow(12_010);
    assert_eq!(bench.started(), [GUARD, OWN_LOGIN, OWN_LOGIN]);
    assert_eq!(bench.says(SLEPT), 1);
}

#[test]
fn a_button_that_was_not_passed_on_before_its_program_went_is_forgotten() {
    for sleeps in [true, false] {
        let (mut bench, first) = Bench::greets(&theirs());
        first.talk.says("power restart");
        if sleeps {
            let now = bench.later(20);
            bench.greeting.woke(&mut bench.server, now);
        } else {
            let how = Ending::Code(1);
            bench.told(Heard::Ended { id: 2, how }, 20);
        }
        assert_eq!(bench.greeting.power_asked(), None, "{sleeps}");
        bench.follow(30);
        assert_eq!(bench.greeting.power_asked(), None, "{sleeps}");
    }
}

#[test]
fn without_the_starter_a_login_that_runs_stays_and_none_comes_after_it() {
    let (mut bench, pair) = Bench::greets(&Login::default());
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(20);
    assert!(!bench.greeting.heard(&mut bench.server, now));
    bench.follow(20);
    assert_eq!(bench.has_ended(), None);
    pair.guard.says("started");
    bench.follow(30);
    assert_eq!(bench.has_ended(), Some(LoginEnd::SessionStarts));
    let (mut bench, pair) = Bench::greets(&Login::default());
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(20);
    bench.greeting.heard(&mut bench.server, now);
    drop(pair.talk);
    bench.follow(30);
    assert_eq!(bench.has_ended(), Some(LoginEnd::Failed));
}

#[test]
fn a_login_without_a_starter_fails_at_once() {
    let mut server = locking();
    let now = Instant::now();
    let guard = Path::new("/usr/lib/bach/bach-guard");
    let login = Login::default();
    let greeting = Greeting::<Fake>::new(None, &login, guard, &mut server, now);
    assert_eq!(greeting.has_ended(), Some(LoginEnd::Failed));
    assert!(server.locked());
}

fn picture_of(told: Option<(String, Vec<OwnedFd>)>) -> Option<u8> {
    let (said, handles) = told?;
    assert_eq!(said, "picture");
    let [picture]: [OwnedFd; 1] = handles.try_into().unwrap();
    let mut dots = [0; PICTURE_BYTES];
    File::from(picture).read_exact_at(&mut dots, 0).unwrap();
    dots.first().copied()
}

const IS_READ: &str = "the picture of whoever logged in last is read";
const GOT_IT: &str = "the login program got the picture";

struct Looks(PathBuf, u32);

impl Looks {
    fn new(name: &str) -> Self {
        let name = format!("bach-greetings-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        let user = rustix::process::geteuid().as_raw();
        fs::write(folder.join(user.to_string()), [6; PICTURE_BYTES]).unwrap();
        Self(folder, user)
    }

    fn greets(&self) -> (Bench, End) {
        let mut bench = Bench::new(&Login::default());
        bench.greeting.finds_looks(self.0.clone());
        let guard = bench.guard(0, 5);
        (bench, guard)
    }

    fn are_read(&self, bench: &mut Bench, guard: &End) {
        guard.says(format!("last {}", self.1));
        let begun = Instant::now();
        while bench.says(IS_READ) == 0 {
            assert!(begun.elapsed() < Duration::from_secs(20));
            bench.follow(6);
        }
    }
}

impl Drop for Looks {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn whoever_logged_in_last_sees_their_picture_from_the_start_when_it_was_read_by_then() {
    let looks = Looks::new("before");
    let (mut bench, guard) = looks.greets();
    looks.are_read(&mut bench, &guard);
    bench.runs(1, 10);
    let talk = line_of(&bench.fake, 1);
    talk.says("login 1");
    bench.follow(10);
    assert_eq!(picture_of(talk.hears()), Some(6));
    let started = talk.hears().unwrap();
    assert_eq!(started.0, "start");
    bench.follow(20);
    assert!(talk.hears().is_none());
}

#[test]
fn a_picture_that_is_read_late_comes_once_and_not_to_the_program_after_a_crash() {
    let looks = Looks::new("late");
    let (mut bench, guard) = looks.greets();
    let pair = bench.joins(guard, 1, 1, 10);
    looks.are_read(&mut bench, &pair.guard);
    assert_eq!(picture_of(pair.talk.hears()), Some(6));
    pair.guard.says(format!("last {}", looks.1));
    bench.follow(20);
    assert!(pair.talk.hears().is_none());
    let how = Ending::Code(1);
    bench.told(Heard::Ended { id: 2, how }, 30);
    bench.tick(5_000);
    let second = bench.joins(pair.guard, 2, 2, 5_010);
    second.guard.says(format!("last {}", looks.1));
    bench.follow(5_020);
    assert!(second.talk.hears().is_none());
    assert_eq!((bench.says(IS_READ), bench.says(GOT_IT)), (1, 1));
}

#[test]
fn a_program_that_shows_nothing_or_breaks_with_the_guard_takes_the_picture_with_it() {
    for (name, breaks) in [("shows-nothing", false), ("breaks", true)] {
        let looks = Looks::new(name);
        let (mut bench, guard) = looks.greets();
        looks.are_read(&mut bench, &guard);
        let lit = (&[spot()], &[lit()]);
        bench.server.screens_and_outputs(Some(lit.0), Some(lit.1));
        bench.runs(1, 10);
        let talk = line_of(&bench.fake, 1);
        talk.says("login 1");
        bench.follow(10);
        assert_eq!(picture_of(talk.hears()), Some(6), "{name}");
        assert_eq!(bench.says(GOT_IT), 1, "{name}");
        let late = if breaks {
            guard.says("broken 1 it sent kim instead of a number");
            bench.follow(20);
            5_000
        } else {
            for at in 1..=SHOWS_WITHIN_MS / 5_000 {
                talk.says("well");
                guard.says("well");
                bench.follow(at * 5_000);
                bench.tick(at * 5_000);
            }
            SHOWS_WITHIN_MS + 5_000
        };
        guard.says("well");
        bench.follow(late);
        bench.tick(late);
        assert_eq!(bench.started(), [GUARD, OWN_LOGIN, OWN_LOGIN], "{name}");
        bench.runs(2, late);
        let second = line_of(&bench.fake, 2);
        second.says("login 1");
        guard.says(format!("last {}", looks.1));
        bench.follow(late);
        let (said, _handles) = second.hears().unwrap();
        assert_eq!(said, "start", "{name}");
        bench.follow(late + 10);
        assert_eq!(second.told(), [""; 0], "{name}");
    }
}

#[test]
fn after_a_sleep_the_new_program_gets_the_picture_too() {
    let looks = Looks::new("sleep");
    let (mut bench, guard) = looks.greets();
    let pair = bench.joins(guard, 1, 1, 10);
    looks.are_read(&mut bench, &pair.guard);
    let now = bench.later(12_000);
    bench.greeting.woke(&mut bench.server, now);
    bench.settles(12_000);
    bench.runs(2, 12_010);
    let talk = line_of(&bench.fake, 2);
    talk.says("login 1");
    bench.follow(12_010);
    assert_eq!(picture_of(talk.hears()), Some(6));
}

fn left_a_place_for(looks: &Looks, bytes: &[u8]) {
    let file = looks.0.join(format!("{}.monitors", looks.1));
    fs::write(file, bytes).unwrap();
}

fn finds_monitors(bench: &mut Bench, looks: &Looks, guard: &End) -> Option<Settings> {
    looks.are_read(bench, guard);
    bench.greeting.monitors_found()
}

const PLACED: &str =
    "version 1\nmain-screen \"big\"\noutput \"big\" {\n    scale 2\n    position x=0 y=0\n}\n";

#[test]
fn the_monitors_stand_as_whoever_logged_in_last_had_them() {
    let looks = Looks::new("monitors");
    left_a_place_for(&looks, PLACED.as_bytes());
    let (mut bench, guard) = looks.greets();
    assert_eq!(bench.greeting.monitors_found(), None);
    let found = finds_monitors(&mut bench, &looks, &guard).unwrap();
    assert_eq!(found.main_screen, ["big"]);
    assert_eq!(found.outputs[0].scale_120, Some(240));
    assert_eq!(bench.greeting.monitors_found(), None);
}

#[test]
fn the_monitors_stand_as_they_did_also_after_a_program_that_failed_and_without_its_picture() {
    for failed_before_the_guard_spoke in [true, false] {
        let looks = Looks::new(&format!("monitors-fail-{failed_before_the_guard_spoke}"));
        left_a_place_for(&looks, PLACED.as_bytes());
        let mut bench = Bench::new(&theirs());
        bench.greeting.finds_looks(looks.0.clone());
        let guard = bench.guard(0, 5);
        let last = format!("last {}", looks.1);
        if !failed_before_the_guard_spoke {
            guard.says(&last);
            bench.follow(6);
        }
        let why = "gone".to_string();
        bench.told(Heard::Failed { id: 2, why }, 10);
        guard.says(&last);
        let begun = Instant::now();
        let found = loop {
            bench.follow(20);
            if let Some(found) = bench.greeting.monitors_found() {
                break found;
            }
            assert!(begun.elapsed() < Duration::from_secs(20));
        };
        assert_eq!(found.main_screen, ["big"]);
        bench.follow(30);
        assert_eq!(bench.greeting.monitors_found(), None);
        assert_eq!(bench.started(), [GUARD, THEIRS, OWN_LOGIN]);
        let second = bench.joins(guard, 2, 2, 40);
        assert!(second.talk.hears().is_none());
        assert_eq!(bench.says(GOT_IT), 0);
    }
}

#[test]
fn what_the_computer_says_about_its_monitors_wins_over_what_a_person_left() {
    let own = "version 1\nmain-screen \"small\"\n";
    let (login, errors) = bach_config::login::read(own.as_bytes());
    assert_eq!(errors, []);
    let looks = Looks::new("own-monitors");
    left_a_place_for(&looks, PLACED.as_bytes());
    let mut bench = Bench::new(&login);
    bench.greeting.finds_looks(looks.0.clone());
    let guard = bench.guard(0, 5);
    assert_eq!(finds_monitors(&mut bench, &looks, &guard), None);
}

#[test]
fn a_file_about_monitors_that_is_wrong_costs_only_itself() {
    let long = format!("{PLACED}{}", " ".repeat(16 * 1024));
    for (name, wrong) in [
        ("long", long.as_bytes()),
        ("empty", b""),
        ("words", b"version 1\nwindow-manager \"theirs\"\n"),
        ("bytes", b"\xff\0{{{{{{{{{{{{{{{{{{{{"),
    ] {
        let looks = Looks::new(&format!("monitors-{name}"));
        left_a_place_for(&looks, wrong);
        let (mut bench, guard) = looks.greets();
        assert_eq!(finds_monitors(&mut bench, &looks, &guard), None, "{name}");
        let says = "it cannot be read how whoever logged in last had the monitors";
        assert_eq!(bench.says(says), 1, "{name}");
    }
}

use std::future::poll_fn;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Command;
use std::sync::mpsc::channel;
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

use xtask::logind::{
    Bus, Lock, StandIn, THE_LID, config, leaves, lets_sleep, no_more, waiting_after_wake,
    waiting_at_start,
};
use zbus::connection::Builder;
use zbus::export::futures_core::Stream;
use zbus::message::Type;
use zbus::{Connection, MatchRule, MessageStream};

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SOON: Duration = Duration::from_secs(10);
const A_MOMENT: Duration = Duration::from_millis(300);
const CLOSED_IN_A_NEW_PROGRAM: u32 = 0o2000000;

type Tried<T> = Result<T, Box<dyn std::error::Error>>;

static A_NEW_PROGRAM_INHERITS_AN_ANSWER_S_DESCRIPTOR: RwLock<()> = RwLock::new(());

fn starting_a_program() -> RwLockWriteGuard<'static, ()> {
    A_NEW_PROGRAM_INHERITS_AN_ANSWER_S_DESCRIPTOR
        .write()
        .unwrap_or_else(PoisonError::into_inner)
}

fn holding_an_answer() -> RwLockReadGuard<'static, ()> {
    A_NEW_PROGRAM_INHERITS_AN_ANSWER_S_DESCRIPTOR
        .read()
        .unwrap_or_else(PoisonError::into_inner)
}

fn copies_a_new_program_would_inherit(lock: &OwnedFd) -> usize {
    let Ok(pipe) = std::fs::read_link(format!("/proc/self/fd/{}", lock.as_raw_fd())) else {
        return 0;
    };
    let Ok(open) = std::fs::read_dir("/proc/self/fd") else {
        return 0;
    };
    open.flatten()
        .filter(|entry| std::fs::read_link(entry.path()).is_ok_and(|to| to == pipe))
        .filter_map(|entry| {
            let about = Path::new("/proc/self/fdinfo").join(entry.file_name());
            let about = std::fs::read_to_string(about).ok()?;
            let flags = about.lines().find_map(|line| line.strip_prefix("flags:"))?;
            u32::from_str_radix(flags.trim(), 8).ok()
        })
        .filter(|flags| flags & CLOSED_IN_A_NEW_PROGRAM == 0)
        .count()
}

fn only_safe_copies_are_left(lock: &OwnedFd) {
    let deadline = Instant::now() + SOON;
    while copies_a_new_program_would_inherit(lock) > 0 {
        assert!(
            Instant::now() < deadline,
            "a copy of the lock that a new program would inherit is still open"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn folder(name: &str) -> Tried<PathBuf> {
    let folder = std::env::temp_dir().join(format!("bach-stand-in-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

fn bus(folder: &Path) -> Tried<(Bus, String)> {
    let address = format!("unix:path={}", folder.join("bus").display());
    let file = folder.join("bus.conf");
    std::fs::write(&file, config(&address))?;
    let no_answer_in_hand = starting_a_program();
    let bus = Bus::start(Path::new("dbus-daemon"), &file)
        .map_err(|why| format!("these tests need dbus-daemon: {why}"))?;
    drop(no_answer_in_hand);
    Ok((bus, address))
}

fn client(address: &str) -> Tried<Connection> {
    Ok(zbus::block_on(async {
        Builder::address(address).build().await
    })?)
}

fn inhibit(client: &Connection, what: &str, mode: &str) -> Tried<OwnedFd> {
    let no_program_starts = holding_an_answer();
    let reply = zbus::block_on(client.call_method(
        Some(LOGIND),
        LOGIND_PATH,
        Some(MANAGER),
        "Inhibit",
        &(what, "a test", "to see the stand-in work", mode),
    ))?;
    let lock: zbus::OwnedFd = reply.body().deserialize()?;
    let lock = OwnedFd::from(lock);
    drop(reply);
    only_safe_copies_are_left(&lock);
    drop(no_program_starts);
    Ok(lock)
}

#[test]
fn the_stand_in_hands_out_a_lock_and_sees_when_it_is_let_go() {
    let folder = folder("lock").unwrap();
    let (bus, address) = bus(&folder).unwrap();
    let logind = StandIn::start(&address).unwrap();
    let client = client(&address).unwrap();
    let lock = inhibit(&client, "sleep", "delay").unwrap();
    let asked = logind.asked(SOON).unwrap();
    assert_eq!(
        (asked.what.as_str(), asked.mode.as_str()),
        ("sleep", "delay")
    );
    assert_eq!(asked.notices, 0);
    assert_eq!(asked.lock(A_MOMENT), Lock::Held);
    let before = Instant::now();
    drop(lock);
    let Lock::LetGo(at) = asked.lock(SOON) else {
        panic!("the stand-in did not see the lock let go");
    };
    assert!(at >= before && at <= Instant::now());
    assert_eq!(asked.lock(A_MOMENT), Lock::LetGo(at));
    assert!(logind.asked(A_MOMENT).is_none());
    bus.stop();
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn each_request_gets_a_lock_of_its_own() {
    let folder = folder("two").unwrap();
    let (bus, address) = bus(&folder).unwrap();
    let logind = StandIn::start(&address).unwrap();
    let client = client(&address).unwrap();
    let first = inhibit(&client, "sleep", "delay").unwrap();
    let second = inhibit(&client, "shutdown", "block").unwrap();
    let asked_first = logind.asked(SOON).unwrap();
    let asked_second = logind.asked(SOON).unwrap();
    assert_eq!(asked_second.what, "shutdown");
    assert_eq!(asked_second.mode, "block");
    drop(second);
    assert!(matches!(asked_second.lock(SOON), Lock::LetGo(_)));
    assert_eq!(asked_first.lock(A_MOMENT), Lock::Held);
    drop(first);
    assert!(matches!(asked_first.lock(SOON), Lock::LetGo(_)));
    bus.stop();
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn the_stand_in_tells_who_asks_for_the_lid_from_who_asks_for_something_else() {
    let folder = folder("lid").unwrap();
    let (bus, address) = bus(&folder).unwrap();
    let logind = StandIn::start(&address).unwrap();
    let client = client(&address).unwrap();
    let docked = zbus::block_on(client.call_method(
        Some(LOGIND),
        LOGIND_PATH,
        Some("org.freedesktop.DBus.Properties"),
        "Get",
        &(MANAGER, "HandleLidSwitchDocked"),
    ))
    .unwrap();
    let docked: zbus::OwnedVariant = docked.body().deserialize().unwrap();
    assert_eq!(String::try_from(docked).unwrap(), "ignore");
    let lid = inhibit(&client, "handle-lid-switch", "block").unwrap();
    let left = leaves(&logind, THE_LID, SOON, A_MOMENT, "a test").unwrap();
    drop(lid);
    assert!(matches!(left.lock(SOON), Lock::LetGo(_)));
    let sleep = inhibit(&client, "sleep", "delay").unwrap();
    let why = leaves(&logind, THE_LID, SOON, A_MOMENT, "a test").err();
    assert!(why.is_some_and(|why| why.contains("not to leave the lid to it")));
    drop(sleep);
    let why = leaves(&logind, THE_LID, A_MOMENT, A_MOMENT, "a test").err();
    assert!(why.is_some_and(|why| why.contains("did not ask")));
    bus.stop();
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn the_stand_in_announces_sleep_and_wake_up_as_logind_does() {
    let folder = folder("announce").unwrap();
    let (bus, address) = bus(&folder).unwrap();
    let logind = StandIn::start(&address).unwrap();
    let client = client(&address).unwrap();
    let mut notices = zbus::block_on(async {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(LOGIND)
            .path(LOGIND_PATH)
            .interface(MANAGER)
            .member("PrepareForSleep")
            .build()
            .unwrap();
        MessageStream::for_match_rule(rule, &client, None)
            .await
            .unwrap()
    });
    let (tell, told) = channel();
    std::thread::spawn(move || {
        while let Some(Ok(notice)) =
            zbus::block_on(poll_fn(|context| Pin::new(&mut notices).poll_next(context)))
        {
            if tell
                .send(notice.body().deserialize::<bool>().unwrap())
                .is_err()
            {
                break;
            }
        }
    });
    let mut heard = Vec::new();
    for (sleeping, count) in [(true, 1), (false, 2)] {
        let before = Instant::now();
        let announced = logind.announce(sleeping).unwrap();
        assert!(announced >= before && announced <= Instant::now());
        heard.push(told.recv_timeout(SOON).unwrap());
        let lock = inhibit(&client, "sleep", "delay").unwrap();
        assert_eq!(logind.asked(SOON).unwrap().notices, count);
        drop(lock);
    }
    assert_eq!(heard, vec![true, false]);
    bus.stop();
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_request_the_stand_in_cannot_read_is_refused_and_the_next_one_is_served() {
    let folder = folder("refused").unwrap();
    let (bus, address) = bus(&folder).unwrap();
    let logind = StandIn::start(&address).unwrap();
    let client = client(&address).unwrap();
    let refused = zbus::block_on(client.call_method(
        Some(LOGIND),
        LOGIND_PATH,
        Some(MANAGER),
        "Inhibit",
        &(7u32,),
    ));
    assert!(refused.is_err());
    assert!(logind.asked(A_MOMENT).is_none());
    let lock = inhibit(&client, "sleep", "delay").unwrap();
    assert!(logind.asked(SOON).is_some());
    drop(lock);
    bus.stop();
    std::fs::remove_dir_all(&folder).unwrap();
}

fn ask(client: &Connection, path: &str, interface: Option<&str>) -> zbus::Result<()> {
    let no_program_starts = holding_an_answer();
    let reply = zbus::block_on(client.call_method(
        Some(LOGIND),
        path,
        interface,
        "Inhibit",
        &("sleep", "a test", "to see the stand-in refuse", "delay"),
    ))?;
    let lock: zbus::OwnedFd = reply.body().deserialize()?;
    let lock = OwnedFd::from(lock);
    drop(reply);
    only_safe_copies_are_left(&lock);
    drop(no_program_starts);
    Ok(())
}

#[test]
fn a_request_to_the_wrong_place_is_refused_as_logind_would() {
    let folder = folder("place").unwrap();
    let (bus, address) = bus(&folder).unwrap();
    let logind = StandIn::start(&address).unwrap();
    let client = client(&address).unwrap();
    assert!(ask(&client, "/org/freedesktop/login1/Wrong", Some(MANAGER)).is_err());
    assert!(ask(&client, LOGIND_PATH, Some("org.freedesktop.login1.Session")).is_err());
    assert!(logind.asked(A_MOMENT).is_none());
    assert!(ask(&client, LOGIND_PATH, None).is_ok());
    assert!(logind.asked(SOON).is_some());
    bus.stop();
    std::fs::remove_dir_all(&folder).unwrap();
}

struct Scene {
    folder: PathBuf,
    bus: Bus,
    logind: StandIn,
    client: Connection,
}

fn scene(name: &str) -> Tried<Scene> {
    let folder = folder(name)?;
    let (bus, address) = bus(&folder)?;
    let logind = StandIn::start(&address)?;
    let client = client(&address)?;
    Ok(Scene {
        folder,
        bus,
        logind,
        client,
    })
}

fn close(scene: Scene) -> Tried<()> {
    scene.bus.stop();
    Ok(std::fs::remove_dir_all(&scene.folder)?)
}

fn later(lock: OwnedFd, after: Duration) {
    std::thread::spawn(move || {
        std::thread::sleep(after);
        drop(lock);
    });
}

#[test]
fn a_program_that_keeps_the_rules_passes_every_check() {
    let scene = scene("good").unwrap();
    let lock = inhibit(&scene.client, "sleep", "delay").unwrap();
    let asked = waiting_at_start(&scene.logind, SOON, A_MOMENT).unwrap();
    later(lock, A_MOMENT);
    lets_sleep(&scene.logind, &asked, SOON).unwrap();
    no_more(&scene.logind, "during the sleep").unwrap();
    scene.logind.announce(false).unwrap();
    let again = inhibit(&scene.client, "sleep", "delay").unwrap();
    waiting_after_wake(&scene.logind, SOON, A_MOMENT).unwrap();
    drop(again);
    close(scene).unwrap();
}

#[test]
fn a_lock_let_go_before_the_sleep_notice_fails_the_check() {
    let scene = scene("early").unwrap();
    drop(inhibit(&scene.client, "sleep", "delay").unwrap());
    let problem = waiting_at_start(&scene.logind, SOON, A_MOMENT).err();
    assert_eq!(
        problem.as_deref(),
        Some("bach let go of its lock before any sleep was announced")
    );
    close(scene).unwrap();
}

#[test]
fn a_lock_let_go_after_the_first_check_but_before_the_sleep_notice_fails_the_check() {
    let scene = scene("gap").unwrap();
    let lock = inhibit(&scene.client, "sleep", "delay").unwrap();
    let asked = waiting_at_start(&scene.logind, SOON, A_MOMENT).unwrap();
    drop(lock);
    assert!(matches!(asked.lock(SOON), Lock::LetGo(_)));
    let problem = lets_sleep(&scene.logind, &asked, SOON).err();
    assert_eq!(
        problem.as_deref(),
        Some("bach let go of its lock before the sleep was announced")
    );
    close(scene).unwrap();
}

#[test]
fn a_second_lock_before_the_sleep_notice_fails_the_check() {
    let scene = scene("second").unwrap();
    let first = inhibit(&scene.client, "sleep", "delay").unwrap();
    let second = inhibit(&scene.client, "sleep", "delay").unwrap();
    let problem = waiting_at_start(&scene.logind, SOON, A_MOMENT).err();
    assert!(problem.is_some_and(|problem| problem.contains("another lock")));
    drop((first, second));
    close(scene).unwrap();
}

#[test]
fn a_lock_that_is_not_a_delay_of_sleep_fails_the_check() {
    let scene = scene("kind").unwrap();
    let lock = inhibit(&scene.client, "shutdown", "block").unwrap();
    let problem = waiting_at_start(&scene.logind, SOON, A_MOMENT).err();
    assert!(problem.is_some_and(|problem| problem.contains("not to delay a sleep")));
    drop(lock);
    close(scene).unwrap();
}

#[test]
fn a_lock_kept_past_the_time_logind_waits_fails_the_check() {
    let scene = scene("kept").unwrap();
    let lock = inhibit(&scene.client, "sleep", "delay").unwrap();
    let asked = waiting_at_start(&scene.logind, SOON, A_MOMENT).unwrap();
    later(lock, Duration::from_millis(900));
    let problem = lets_sleep(&scene.logind, &asked, A_MOMENT).err();
    assert_eq!(
        problem.as_deref(),
        Some("bach still made logind wait 0 seconds after the sleep notice")
    );
    close(scene).unwrap();
}

#[test]
fn a_new_lock_taken_before_the_wake_up_notice_fails_the_checks() {
    let scene = scene("eager").unwrap();
    let lock = inhibit(&scene.client, "sleep", "delay").unwrap();
    let asked = waiting_at_start(&scene.logind, SOON, A_MOMENT).unwrap();
    later(lock, A_MOMENT);
    lets_sleep(&scene.logind, &asked, SOON).unwrap();
    let eager = inhibit(&scene.client, "sleep", "delay").unwrap();
    let problem = no_more(&scene.logind, "during the sleep").err();
    assert!(problem.is_some_and(|problem| problem.contains("another lock")));
    drop(eager);
    close(scene).unwrap();
}

#[test]
fn a_new_lock_from_before_the_wake_up_notice_is_not_taken_for_one_after_it() {
    let scene = scene("queued").unwrap();
    let lock = inhibit(&scene.client, "sleep", "delay").unwrap();
    let asked = waiting_at_start(&scene.logind, SOON, A_MOMENT).unwrap();
    later(lock, A_MOMENT);
    lets_sleep(&scene.logind, &asked, SOON).unwrap();
    let eager = inhibit(&scene.client, "sleep", "delay").unwrap();
    scene.logind.announce(false).unwrap();
    let problem = waiting_after_wake(&scene.logind, SOON, A_MOMENT).err();
    assert_eq!(
        problem.as_deref(),
        Some(
            "bach asked logind to wait for it after 1 of the stand-in's notices, not after the wake-up"
        )
    );
    drop(eager);
    close(scene).unwrap();
}

#[test]
fn no_new_lock_or_one_let_go_at_once_after_the_wake_up_fails_the_check() {
    let scene = scene("after").unwrap();
    scene.logind.announce(true).unwrap();
    scene.logind.announce(false).unwrap();
    let problem = waiting_after_wake(&scene.logind, A_MOMENT, A_MOMENT).err();
    assert_eq!(
        problem.as_deref(),
        Some("bach did not ask logind to wait for it after the wake-up")
    );
    drop(inhibit(&scene.client, "sleep", "delay").unwrap());
    let problem = waiting_after_wake(&scene.logind, SOON, A_MOMENT).err();
    assert_eq!(
        problem.as_deref(),
        Some("bach let go of its lock with no sleep announced")
    );
    close(scene).unwrap();
}

#[test]
fn a_program_started_while_an_answer_is_in_hand_does_not_keep_the_lock() {
    let scene = scene("inherited").unwrap();
    let nobody_else_takes_a_lock = starting_a_program();
    let reply = zbus::block_on(scene.client.call_method(
        Some(LOGIND),
        LOGIND_PATH,
        Some(MANAGER),
        "Inhibit",
        &("sleep", "a test", "to see no program inherit it", "delay"),
    ))
    .unwrap();
    let lock: zbus::OwnedFd = reply.body().deserialize().unwrap();
    let lock = OwnedFd::from(lock);
    assert_eq!(copies_a_new_program_would_inherit(&lock), 0);
    let mut program = Command::new("sleep").arg("30").spawn().unwrap();
    let asked = scene.logind.asked(SOON).unwrap();
    assert_eq!(asked.lock(A_MOMENT), Lock::Held);
    drop(reply);
    drop(lock);
    assert!(matches!(asked.lock(SOON), Lock::LetGo(_)));
    assert!(program.try_wait().unwrap().is_none());
    program.kill().unwrap();
    program.wait().unwrap();
    drop(nobody_else_takes_a_lock);
    close(scene).unwrap();
}

use std::cell::Cell;
use std::future::{Future, poll_fn};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::pin::pin;
use std::task::{Poll, Waker};
use std::thread::{Builder, sleep};
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use rustix::time::{
    ClockId, Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, clock_gettime,
    timerfd_create, timerfd_settime,
};

use zbus::{Connection, OwnedVariant};

use super::logind::{ANSWER_WITHIN, LOGIND, LOGIND_PATH, MANAGER, PROPERTIES, connect};
use crate::wayland::{Power, Undone};

const LATE: &str = "logind did not answer in time";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    Any,
    Battery,
    Charger,
}

fn since_boot() -> Duration {
    Duration::try_from(clock_gettime(ClockId::Boottime)).unwrap_or(Duration::MAX)
}

struct Until<C> {
    end: Duration,
    clock: C,
}

impl<C: Fn() -> Duration> Until<C> {
    fn after(patience: Duration, clock: C) -> Until<C> {
        let end = clock().saturating_add(patience);
        Until { end, clock }
    }

    fn left(&self) -> Duration {
        self.end.saturating_sub((self.clock)())
    }
}

pub fn asks<T>(
    address: Option<String>,
    power: Power,
    on: Supply,
    still: impl Fn() -> bool + Send + 'static,
    tell: T,
) -> Result<(), String>
where
    T: FnOnce(Result<(), Undone>) + Send + 'static,
{
    let until = Until::after(ANSWER_WITHIN, since_boot);
    Builder::new()
        .name("bach-power".to_string())
        .spawn(move || tell(answered(address.as_deref(), power, on, &still, &until)))
        .map(drop)
        .map_err(|e| format!("cannot start the thread that asks logind: {e}"))
}

pub fn asks_for_the_supply<T>(address: Option<String>, tell: T) -> Result<(), String>
where
    T: FnOnce(Result<Supply, String>) + Send + 'static,
{
    let until = Until::after(ANSWER_WITHIN, since_boot);
    Builder::new()
        .name("bach-supply".to_string())
        .spawn(move || {
            let asks = async { supply(&connect(address.as_deref()).await?).await };
            let answer = zbus::block_on(before(&until, asks));
            tell(answer.and_then(|answer| answer.unwrap_or_else(|| Err(LATE.to_string()))));
        })
        .map(drop)
        .map_err(|e| format!("cannot start the thread that asks logind: {e}"))
}

fn answered(
    address: Option<&str>,
    power: Power,
    on: Supply,
    still: &impl Fn() -> bool,
    until: &Until<impl Fn() -> Duration>,
) -> Result<(), Undone> {
    let is_sent = Cell::new(false);
    let asks = passes_on(address, power, on, still, until, &is_sent);
    match zbus::block_on(before(until, asks)) {
        Ok(Some(answer)) => answer,
        Ok(None) if is_sent.get() => Err(Undone::Unsure(LATE.to_string())),
        Ok(None) => Err(Undone::Refused(LATE.to_string())),
        Err(why) => Err(Undone::Refused(why)),
    }
}

async fn before<T>(
    until: &Until<impl Fn() -> Duration>,
    work: impl Future<Output = T>,
) -> Result<Option<T>, String> {
    let mut work = pin!(work);
    let mut waits = None;
    poll_fn(|context| {
        let left = until.left();
        if left.is_zero() {
            return Poll::Ready(Ok(None));
        }
        if waits.is_none() {
            match wakes_after(left, context.waker().clone()) {
                Ok(wanted) => waits = Some(wanted),
                Err(e) => return Poll::Ready(Err(format!("cannot set a clock: {e}"))),
            }
        }
        work.as_mut().poll(context).map(|done| Ok(Some(done)))
    })
    .await
}

fn wakes_after(left: Duration, waker: Waker) -> io::Result<UnixStream> {
    let (wanted, line) = UnixStream::pair()?;
    let clock = timerfd_create(TimerfdClockId::Boottime, TimerfdFlags::CLOEXEC)?;
    let rings = Itimerspec {
        it_interval: Timespec::default(),
        it_value: Timespec::try_from(left).map_err(io::Error::other)?,
    };
    timerfd_settime(&clock, TimerfdTimerFlags::empty(), &rings)?;
    Builder::new().spawn(move || {
        if rang(&clock, &line, left) {
            waker.wake();
        }
    })?;
    Ok(wanted)
}

fn rang(clock: &OwnedFd, line: &UnixStream, left: Duration) -> bool {
    let mut looked = [
        PollFd::new(clock, PollFlags::IN),
        PollFd::new(line, PollFlags::IN),
    ];
    loop {
        match poll(&mut looked, None) {
            Ok(_) => {
                let [clock, _] = &looked;
                return !clock.revents().is_empty();
            }
            Err(Errno::INTR) => {}
            Err(_) => {
                sleep(left);
                return true;
            }
        }
    }
}

async fn passes_on(
    address: Option<&str>,
    power: Power,
    on: Supply,
    still: &impl Fn() -> bool,
    until: &Until<impl Fn() -> Duration>,
    is_sent: &Cell<bool>,
) -> Result<(), Undone> {
    let method = match power {
        Power::Sleep => "Suspend",
        Power::Restart => "Reboot",
        Power::Off => "PowerOff",
    };
    let bus = connect(address).await.map_err(Undone::Refused)?;
    let is_on = on == Supply::Any || on == supply(&bus).await.map_err(Undone::Refused)?;
    if !is_on || !still() {
        return Ok(());
    }
    let may_ask_for_a_password = false;
    if until.left().is_zero() {
        return Err(Undone::Refused(LATE.to_string()));
    }
    is_sent.set(true);
    let with = (may_ask_for_a_password,);
    let answer = bus.call_method(Some(LOGIND), LOGIND_PATH, Some(MANAGER), method, &with);
    answer.await.map(drop).map_err(|error| {
        if is_a_no(&error) {
            Undone::Refused(format!("logind did not do it: {error}"))
        } else {
            Undone::Unsure(format!("logind did not answer: {error}"))
        }
    })
}

async fn supply(bus: &Connection) -> Result<Supply, String> {
    let asks = (MANAGER, "OnExternalPower");
    let answer = bus.call_method(Some(LOGIND), LOGIND_PATH, Some(PROPERTIES), "Get", &asks);
    let plugged = answer
        .await
        .and_then(|reply| reply.body().deserialize::<OwnedVariant>())
        .and_then(bool::try_from)
        .map_err(|error| format!("logind did not say whether the charger is in: {error}"))?;
    Ok(if plugged {
        Supply::Charger
    } else {
        Supply::Battery
    })
}

fn is_a_no(error: &zbus::Error) -> bool {
    use zbus::fdo::Error;
    match error {
        zbus::Error::FDO(error) => !matches!(
            **error,
            Error::NoReply(_) | Error::Disconnected(_) | Error::Timeout(_) | Error::TimedOut(_)
        ),
        zbus::Error::MethodError(..) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::pin::Pin;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::mpsc::{Receiver, TryRecvError, channel};
    use std::task::{Context, Wake, Waker};
    use std::time::Instant;

    use zbus::connection::Builder;
    use zbus::export::futures_core::Stream;
    use zbus::message::Type;
    use zbus::{Connection, MessageStream, Variant};

    use super::super::test_bus::{Bus, address, folder};
    use super::Supply::{Any, Battery, Charger};
    use super::*;

    const SOON: Duration = Duration::from_secs(10);
    const A_MOMENT: Duration = Duration::from_millis(300);
    const REFUSED: &str = "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired";

    #[derive(Clone, Copy, PartialEq)]
    enum Says {
        Yes,
        No,
        Nothing,
    }

    fn logind(bus: &Bus, says: Says) -> (Connection, Receiver<(String, bool)>) {
        logind_with(bus, says, false)
    }

    fn logind_with(bus: &Bus, says: Says, charger: bool) -> (Connection, Receiver<(String, bool)>) {
        let (connection, mut calls) = zbus::block_on(async {
            let builder = Builder::address(bus.address().as_str());
            let connection = builder.build().await.unwrap();
            let calls = MessageStream::from(&connection);
            connection.request_name(LOGIND).await.unwrap();
            (connection, calls)
        });
        let (tell, asked) = channel();
        let serving = connection.clone();
        std::thread::spawn(move || {
            zbus::block_on(async {
                while let Some(Ok(call)) =
                    poll_fn(|context| Pin::new(&mut calls).poll_next(context)).await
                {
                    if call.message_type() != Type::MethodCall {
                        continue;
                    }
                    let header = call.header();
                    let at = header.path().unwrap().as_str();
                    let of = header.interface().unwrap().as_str();
                    if (at, of) == (LOGIND_PATH, PROPERTIES) {
                        let asked: (String, String) = call.body().deserialize().unwrap();
                        assert_eq!(asked, (MANAGER.into(), "OnExternalPower".into()));
                        let _ = serving.reply(&header, &Variant::from(charger)).await;
                        continue;
                    }
                    assert_eq!((at, of), (LOGIND_PATH, MANAGER));
                    let may_ask: bool = call.body().deserialize().unwrap();
                    let method = header.member().unwrap().to_string();
                    let _ = tell.send((method, may_ask));
                    let _ = match says {
                        Says::Yes => serving.reply(&header, &()).await,
                        Says::No => serving.reply_error(&header, REFUSED, &"not you").await,
                        Says::Nothing => continue,
                    };
                }
            });
        });
        (connection, asked)
    }

    fn within(patience: Duration) -> Until<impl Fn() -> Duration> {
        Until::after(patience, since_boot)
    }

    fn asked(bus: &Bus, power: Power, on: Supply) -> Result<(), Undone> {
        let (tell, done) = channel();
        asks(Some(bus.address()), power, on, always, move |answer| {
            tell.send(answer).unwrap();
        })
        .unwrap();
        done.recv_timeout(SOON).unwrap()
    }

    fn always() -> bool {
        true
    }

    fn refused(answer: Result<(), Undone>) -> String {
        match answer {
            Err(Undone::Refused(why)) => why,
            other => panic!("a refusal, not {other:?}"),
        }
    }

    #[test]
    fn each_button_is_one_call_to_logind_which_may_ask_nobody_for_a_password() {
        let bus = Bus::start(folder());
        let (_connection, heard) = logind(&bus, Says::Yes);
        for (power, method) in [
            (Power::Sleep, "Suspend"),
            (Power::Restart, "Reboot"),
            (Power::Off, "PowerOff"),
        ] {
            assert_eq!(asked(&bus, power, Any), Ok(()));
            let call = heard.recv_timeout(SOON);
            assert_eq!(call, Ok((method.to_string(), false)));
        }
    }

    #[test]
    fn a_sleep_for_the_battery_or_the_charger_comes_only_with_that_one() {
        for charger in [false, true] {
            let bus = Bus::start(folder());
            let (_connection, heard) = logind_with(&bus, Says::Yes, charger);
            for (on, sleeps) in [(Any, true), (Battery, !charger), (Charger, charger)] {
                assert_eq!(asked(&bus, Power::Sleep, on), Ok(()));
                assert_eq!(heard.try_recv().is_ok(), sleeps, "{on:?}, {charger}");
            }
        }
    }

    #[test]
    fn logind_says_whether_the_charger_is_in() {
        let told = |address: String| {
            let (tell, done) = channel();
            asks_for_the_supply(Some(address), move |answer| tell.send(answer).unwrap()).unwrap();
            done.recv_timeout(SOON).unwrap()
        };
        for (charger, supply) in [(false, Battery), (true, Charger)] {
            let bus = Bus::start(folder());
            let (_connection, _heard) = logind_with(&bus, Says::Yes, charger);
            assert_eq!(told(bus.address()), Ok(supply));
        }
        assert!(told(address(&folder())).is_err());
    }

    #[test]
    fn a_sleep_whose_reason_is_gone_by_then_is_not_asked_for() {
        let bus = Bus::start(folder());
        let (_connection, heard) = logind(&bus, Says::Yes);
        for on in [Any, Battery] {
            let answer = answered(
                Some(&bus.address()),
                Power::Sleep,
                on,
                &|| false,
                &within(SOON),
            );
            assert_eq!(answer, Ok(()));
        }
        assert!(heard.try_recv().is_err());
    }

    #[test]
    fn a_logind_that_refuses_or_is_not_there_did_not_do_it() {
        let bus = Bus::start(folder());
        let gone = refused(asked(&bus, Power::Off, Any));
        assert!(gone.starts_with("logind did not do it: "), "{gone}");
        let (_connection, _heard) = logind(&bus, Says::No);
        let why = refused(asked(&bus, Power::Restart, Any));
        assert!(why.contains("not you"), "{why}");
        drop(bus);
        let nowhere = address(&folder());
        let why = refused(answered(
            Some(&nowhere),
            Power::Sleep,
            Any,
            &always,
            &within(SOON),
        ));
        assert!(why.starts_with("cannot connect to the system bus"), "{why}");
    }

    #[test]
    fn a_logind_that_heard_it_and_does_not_answer_may_still_do_it() {
        let mut bus = Bus::start(folder());
        let (_connection, heard) = logind(&bus, Says::Nothing);
        let answer = answered(
            Some(&bus.address()),
            Power::Off,
            Any,
            &always,
            &within(A_MOMENT),
        );
        assert_eq!(answer, Err(Undone::Unsure(LATE.to_string())));
        assert_eq!(heard.try_recv(), Ok(("PowerOff".to_string(), false)));
        let (tell, done) = channel();
        asks(
            Some(bus.address()),
            Power::Sleep,
            Any,
            always,
            move |answer| {
                tell.send(answer).unwrap();
            },
        )
        .unwrap();
        heard.recv_timeout(SOON).unwrap();
        bus.stop();
        let answer = done.recv_timeout(SOON).unwrap();
        assert!(matches!(answer, Err(Undone::Unsure(_))), "{answer:?}");
    }

    #[derive(Default)]
    struct Woken(AtomicBool);

    impl Wake for Woken {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::Release);
        }
    }

    #[test]
    fn what_is_too_late_is_never_begun() {
        let mut begun = false;
        let work = poll_fn(|_| {
            begun = true;
            Poll::Ready(())
        });
        let over = within(Duration::ZERO);
        assert_eq!(zbus::block_on(before(&over, work)), Ok(None));
        assert!(!begun);
        let nowhere = address(&folder());
        let why = refused(answered(Some(&nowhere), Power::Off, Any, &always, &over));
        assert_eq!(why, LATE);
    }

    fn copies(mut from: UnixStream, mut to: UnixStream) {
        std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(count @ 1..) = from.read(&mut bytes) {
                if to.write_all(&bytes[..count]).is_err() {
                    break;
                }
            }
        });
    }

    fn comes_to(door: &UnixListener, done: &Receiver<Result<(), Undone>>) -> UnixStream {
        door.set_nonblocking(true).unwrap();
        let begun = Instant::now();
        loop {
            match door.accept() {
                Ok((near, _)) => {
                    near.set_nonblocking(false).unwrap();
                    return near;
                }
                Err(error) => assert_eq!(error.kind(), io::ErrorKind::WouldBlock),
            }
            assert!(begun.elapsed() < SOON, "nobody came to the bus");
            assert_eq!(done.try_recv(), Err(TryRecvError::Empty));
            sleep(Duration::from_millis(5));
        }
    }

    fn after_a_sleep_of(asleep: Duration) -> (Result<(), Undone>, Option<(String, bool)>) {
        let home = folder();
        let bus = Bus::start(home.clone());
        let (_connection, heard) = logind(&bus, Says::Yes);
        let slow = home.join("slow");
        std::fs::create_dir(&slow).unwrap();
        let door = UnixListener::bind(slow.join("bus")).unwrap();
        let slept = Arc::new(AtomicU64::new(0));
        let clock = Arc::clone(&slept);
        let boot = move || since_boot() + Duration::from_secs(clock.load(Ordering::Acquire));
        let (tell, done) = channel();
        let at = address(&slow);
        std::thread::spawn(move || {
            let until = Until::after(ANSWER_WITHIN, boot);
            tell.send(answered(Some(&at), Power::Restart, Any, &always, &until))
        });
        let near = comes_to(&door, &done);
        slept.store(asleep.as_secs(), Ordering::Release);
        let far = UnixStream::connect(home.join("bus")).unwrap();
        copies(near.try_clone().unwrap(), far.try_clone().unwrap());
        copies(far, near);
        let answer = done.recv_timeout(SOON).unwrap();
        (answer, heard.try_recv().ok())
    }

    #[test]
    fn what_was_asked_before_a_sleep_is_not_begun_after_it() {
        let begun = ("Reboot".to_string(), false);
        assert_eq!(after_a_sleep_of(Duration::ZERO), (Ok(()), Some(begun)));
        let late = Err(Undone::Refused(LATE.to_string()));
        assert_eq!(after_a_sleep_of(Duration::from_secs(600)), (late, None));
    }

    #[test]
    fn the_thread_that_waits_ends_with_the_request() {
        let woken = Arc::new(Woken::default());
        let waker = Waker::from(Arc::clone(&woken));
        let mut context = Context::from_waker(&waker);
        let until = within(Duration::from_secs(3_600));
        for _ in 0..50 {
            let mut asks = Box::pin(before(&until, async { 7 }));
            let done = asks.as_mut().poll(&mut context);
            assert_eq!(done, Poll::Ready(Ok(Some(7))));
        }
        let begun = Instant::now();
        while Arc::strong_count(&woken) > 2 {
            assert!(begun.elapsed() < SOON, "threads still wait");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!woken.0.load(Ordering::Acquire));
    }

    #[test]
    fn a_bus_that_takes_the_line_and_says_nothing_holds_nobody_up() {
        let folder = folder();
        let mute = UnixListener::bind(folder.join("bus")).unwrap();
        let begun = Instant::now();
        let answer = answered(
            Some(&address(&folder)),
            Power::Off,
            Any,
            &always,
            &within(A_MOMENT),
        );
        assert_eq!(answer, Err(Undone::Refused(LATE.to_string())));
        assert!(begun.elapsed() < SOON);
        drop(mute);
    }
}

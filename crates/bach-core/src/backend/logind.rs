use std::future::{Future, poll_fn};
use std::num::NonZeroUsize;
use std::os::fd::OwnedFd;
use std::pin::{Pin, pin};
use std::task::Poll;
use std::time::Duration;

use zbus::connection::Builder;
use zbus::export::futures_core::Stream;
use zbus::message::Type;
use zbus::{Connection, MatchRule, Message, MessageStream};

pub(super) const LOGIND: &str = "org.freedesktop.login1";
pub(super) const LOGIND_PATH: &str = "/org/freedesktop/login1";
pub(super) const MANAGER: &str = "org.freedesktop.login1.Manager";
pub(super) const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
pub(crate) const BUS: &str = "org.freedesktop.DBus";
pub(crate) const BUS_PATH: &str = "/org/freedesktop/DBus";
const WHY: &str = "Bach switches the screens off before the machine sleeps";
const ABSENT: &str = "logind is not on the system bus";
const LEFT: &str = "logind left the system bus";
pub(super) const ASKING_CLOSED: &str =
    "the system bus closed the connection Bach asks its questions on";
pub(crate) const ANSWER_WITHIN: Duration = Duration::from_secs(5);
pub(crate) const FIRST_RETRY: Duration = Duration::from_secs(1);
pub(crate) const LONGEST_RETRY: Duration = Duration::from_secs(60);
pub(super) const SIGNALS_QUEUED: NonZeroUsize = match NonZeroUsize::new(16) {
    Some(queued) => queued,
    None => NonZeroUsize::MIN,
};

#[derive(Debug)]
pub enum Notice {
    Listening,
    Protected,
    Sleeping(Option<OwnedFd>),
    Woke,
    Unprotected(String),
    Deaf(String),
}

enum End {
    Lost(String),
    Unwanted,
}

pub fn start<T>(address: Option<String>, tell: T) -> Result<(), String>
where
    T: Fn(Notice) -> bool + Send + 'static,
{
    std::thread::Builder::new()
        .name("bach-sleep".to_string())
        .spawn(move || listen(address.as_deref(), &tell, owner, std::thread::sleep))
        .map(drop)
        .map_err(|e| format!("cannot start the thread that listens to logind: {e}"))
}

fn listen(
    address: Option<&str>,
    tell: &impl Fn(Notice) -> bool,
    look: impl AsyncFn(&Connection) -> Result<Option<String>, String>,
    mut rest: impl FnMut(Duration),
) {
    let mut wait = FIRST_RETRY;
    let mut reported = false;
    loop {
        let end = zbus::block_on(async {
            let (asking, signals, owners) = match open(address).await {
                Ok(opened) => opened,
                Err(why) => return End::Lost(why),
            };
            let owner = match look(&asking).await {
                Ok(owner) => owner,
                Err(why) => return End::Lost(why),
            };
            wait = FIRST_RETRY;
            reported = false;
            follow(&asking, signals, owners, owner, tell).await
        });
        match end {
            End::Unwanted => return,
            End::Lost(why) => {
                if !reported && !tell(Notice::Deaf(why)) {
                    return;
                }
                reported = true;
            }
        }
        rest(wait);
        wait = wait.saturating_mul(2).min(LONGEST_RETRY);
    }
}

async fn open(address: Option<&str>) -> Result<(Connection, MessageStream, MessageStream), String> {
    let listening = connect(address).await?;
    let asking = connect(address).await?;
    let sleep = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(LOGIND)
        .path(LOGIND_PATH)
        .interface(MANAGER)
        .member("PrepareForSleep")
        .build()
        .map_err(|e| format!("cannot describe logind's sleep notice: {e}"))?;
    let owners = owners(&listening).await?;
    let signals = MessageStream::for_match_rule(sleep, &listening, Some(SIGNALS_QUEUED))
        .await
        .map_err(|e| format!("cannot ask the system bus for logind's sleep notices: {e}"))?;
    Ok((asking, signals, owners))
}

pub(super) async fn owners(listening: &Connection) -> Result<MessageStream, String> {
    let owner = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(BUS)
        .path(BUS_PATH)
        .interface(BUS)
        .member("NameOwnerChanged")
        .arg(0, LOGIND)
        .build()
        .map_err(|e| format!("cannot describe the notice that logind came or went: {e}"))?;
    MessageStream::for_match_rule(owner, listening, Some(SIGNALS_QUEUED))
        .await
        .map_err(|e| format!("cannot ask the system bus whether logind is there: {e}"))
}

pub(super) async fn connect(address: Option<&str>) -> Result<Connection, String> {
    let builder = match address {
        Some(address) => Builder::address(address),
        None => Builder::system(),
    };
    builder
        .method_timeout(ANSWER_WITHIN)
        .build()
        .await
        .map_err(|e| format!("cannot connect to the system bus: {e}"))
}

enum Heard {
    Sleep(Message),
    Owner(Message),
    End(String),
}

async fn follow(
    connection: &Connection,
    mut signals: MessageStream,
    mut owners: MessageStream,
    mut owner: Option<String>,
    tell: &impl Fn(Notice) -> bool,
) -> End {
    let mut lock = if let Some(known) = owner.as_deref() {
        match present(connection, known, tell).await {
            Ok(lock) => lock,
            Err(end) => return end,
        }
    } else if tell(Notice::Deaf(ABSENT.to_string())) {
        None
    } else {
        return End::Unwanted;
    };
    loop {
        let wanted = match next(connection, &mut signals, &mut owners).await {
            Heard::End(why) => return End::Lost(why),
            Heard::Owner(message) => match changed(&message, owner.as_deref()) {
                Some(next) => {
                    let left = owner.is_some();
                    owner = next;
                    drop(lock.take());
                    let wanted = !left || tell(Notice::Deaf(LEFT.to_string()));
                    if wanted && let Some(known) = owner.as_deref() {
                        lock = match present(connection, known, tell).await {
                            Ok(lock) => lock,
                            Err(end) => return end,
                        };
                    }
                    wanted
                }
                None => true,
            },
            Heard::Sleep(message) => match announced(&message, owner.as_deref()) {
                Some(true) => tell(Notice::Sleeping(lock.take())),
                Some(false) => {
                    let wanted = tell(Notice::Woke);
                    if wanted
                        && lock.is_none()
                        && let Some(known) = owner.as_deref()
                    {
                        lock = match delay(connection, known, tell).await {
                            Ok(lock) => lock,
                            Err(end) => return end,
                        };
                    }
                    wanted
                }
                None => true,
            },
        };
        if !wanted {
            return End::Unwanted;
        }
    }
}

async fn present(
    connection: &Connection,
    owner: &str,
    tell: &impl Fn(Notice) -> bool,
) -> Result<Option<OwnedFd>, End> {
    if !tell(Notice::Listening) {
        return Err(End::Unwanted);
    }
    delay(connection, owner, tell).await
}

async fn next(
    asking: &Connection,
    signals: &mut MessageStream,
    owners: &mut MessageStream,
) -> Heard {
    let mut closed = pin!(asking.closed());
    poll_fn(|context| {
        if let Poll::Ready(item) = Pin::new(&mut *owners).poll_next(context) {
            return Poll::Ready(heard(item, Heard::Owner));
        }
        if let Poll::Ready(item) = Pin::new(&mut *signals).poll_next(context) {
            return Poll::Ready(heard(item, Heard::Sleep));
        }
        if closed.as_mut().poll(context).is_ready() {
            return Poll::Ready(Heard::End(ASKING_CLOSED.to_string()));
        }
        Poll::Pending
    })
    .await
}

fn heard(item: Option<zbus::Result<Message>>, kind: impl Fn(Message) -> Heard) -> Heard {
    arrived(item).map_or_else(Heard::End, kind)
}

pub(super) fn arrived(item: Option<zbus::Result<Message>>) -> Result<Message, String> {
    match item {
        Some(Ok(message)) => Ok(message),
        Some(Err(error)) => Err(format!("the system bus failed: {error}")),
        None => Err("the system bus closed the connection".to_string()),
    }
}

pub(super) fn changed(message: &Message, owner: Option<&str>) -> Option<Option<String>> {
    let header = message.header();
    let (name, old, new): (String, String, String) = message.body().deserialize().ok()?;
    next_owner(header.sender()?.as_str(), &name, owner, &old, &new)
}

fn next_owner(
    sender: &str,
    name: &str,
    owner: Option<&str>,
    old: &str,
    new: &str,
) -> Option<Option<String>> {
    let news = sender == BUS && name == LOGIND && owner.unwrap_or("") == old && old != new;
    news.then(|| (!new.is_empty()).then(|| new.to_string()))
}

pub(super) async fn owner(connection: &Connection) -> Result<Option<String>, String> {
    let answer = connection
        .call_method(Some(BUS), BUS_PATH, Some(BUS), "GetNameOwner", &LOGIND)
        .await
        .and_then(|reply| reply.body().deserialize::<String>());
    answered(answer)
}

fn answered(answer: zbus::Result<String>) -> Result<Option<String>, String> {
    match answer {
        Ok(owner) => Ok(Some(owner)),
        Err(zbus::Error::FDO(error)) if matches!(*error, zbus::fdo::Error::NameHasNoOwner(_)) => {
            Ok(None)
        }
        Err(error) => Err(format!(
            "the system bus did not say whether logind is there: {error}"
        )),
    }
}

fn announced(message: &Message, owner: Option<&str>) -> Option<bool> {
    let header = message.header();
    if !from_logind(header.sender()?.as_str(), owner?) {
        return None;
    }
    message.body().deserialize::<bool>().ok()
}

pub(super) fn from_logind(sender: &str, owner: &str) -> bool {
    sender.starts_with(':') && sender == owner
}

async fn delay(
    connection: &Connection,
    owner: &str,
    tell: &impl Fn(Notice) -> bool,
) -> Result<Option<OwnedFd>, End> {
    let (lock, notice) = match inhibit(connection, owner, ("sleep", WHY, "delay")).await {
        Ok(lock) => (Some(lock), Notice::Protected),
        Err(why) => (
            None,
            Notice::Unprotected(format!(
                "logind refused to wait for Bach before a sleep: {why}"
            )),
        ),
    };
    if tell(notice) {
        Ok(lock)
    } else {
        Err(End::Unwanted)
    }
}

pub(super) async fn inhibit(
    connection: &Connection,
    owner: &str,
    (what, why, mode): (&str, &str, &str),
) -> Result<OwnedFd, String> {
    let reply = connection
        .call_method(
            Some(owner),
            LOGIND_PATH,
            Some(MANAGER),
            "Inhibit",
            &(what, "Bach", why, mode),
        )
        .await
        .map_err(|e| e.to_string())?;
    let lock: zbus::OwnedFd = reply
        .body()
        .deserialize()
        .map_err(|e| format!("its answer cannot be read: {e}"))?;
    Ok(lock.into())
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};

    use super::*;
    use crate::backend::test_bus::{Bus, address, folder};

    const SOON: Duration = Duration::from_secs(10);
    const A_MOMENT: Duration = Duration::from_millis(300);

    struct Asked {
        what: String,
        mode: String,
        released: Receiver<()>,
    }

    struct FakeLogind {
        connection: Connection,
        asked: Receiver<Asked>,
        refuses: Arc<AtomicBool>,
        stalls: Arc<AtomicBool>,
        stalled: Receiver<Sender<()>>,
    }

    impl FakeLogind {
        fn start(bus: &Bus) -> FakeLogind {
            FakeLogind::at(bus.address().as_str())
        }

        fn at(address: &str) -> FakeLogind {
            let (connection, calls) = zbus::block_on(async {
                let connection = Builder::address(address).build().await.unwrap();
                let calls = MessageStream::from(&connection);
                connection.request_name(LOGIND).await.unwrap();
                (connection, calls)
            });
            let (tell, asked) = channel();
            let (stall, stalled) = channel();
            let refuses = Arc::new(AtomicBool::new(false));
            let stalls = Arc::new(AtomicBool::new(false));
            let serving = connection.clone();
            let moods = Moods {
                refuses: refuses.clone(),
                stalls: stalls.clone(),
                stall,
            };
            std::thread::spawn(move || zbus::block_on(serve(serving, calls, tell, moods)));
            FakeLogind {
                connection,
                asked,
                refuses,
                stalls,
                stalled,
            }
        }

        fn asked(&self) -> Asked {
            self.asked
                .recv_timeout(SOON)
                .expect("Bach never asked logind to wait")
        }

        fn announce(&self, sleeping: bool) {
            announce(&self.connection, None, sleeping);
        }

        fn leave(&self) {
            zbus::block_on(async { self.connection.release_name(LOGIND).await.unwrap() });
        }

        fn vanish(self) {
            zbus::block_on(self.connection.close()).unwrap();
        }
    }

    struct Moods {
        refuses: Arc<AtomicBool>,
        stalls: Arc<AtomicBool>,
        stall: Sender<Sender<()>>,
    }

    async fn serve(
        connection: Connection,
        mut calls: MessageStream,
        tell: Sender<Asked>,
        moods: Moods,
    ) {
        while let Some(Ok(call)) = poll_fn(|context| Pin::new(&mut calls).poll_next(context)).await
        {
            let header = call.header();
            let inhibit = call.message_type() == Type::MethodCall
                && header.member().map(|member| member.as_str()) == Some("Inhibit");
            if !inhibit {
                continue;
            }
            if moods.stalls.load(Ordering::Relaxed) {
                let (go, gone) = channel();
                let _ = moods.stall.send(go);
                let _ = gone.recv_timeout(SOON);
            }
            if moods.refuses.load(Ordering::Relaxed) {
                connection
                    .reply_error(&header, "org.freedesktop.DBus.Error.AccessDenied", &"no")
                    .await
                    .unwrap();
                continue;
            }
            let (what, _who, _why, mode): (String, String, String, String) =
                call.body().deserialize().unwrap();
            let (mut reader, writer) = std::io::pipe().unwrap();
            let lock = zbus::OwnedFd::from(OwnedFd::from(writer));
            connection.reply(&header, &lock).await.unwrap();
            drop(lock);
            let (gone, released) = channel();
            std::thread::spawn(move || {
                let mut rest = Vec::new();
                let _ = reader.read_to_end(&mut rest);
                let _ = gone.send(());
            });
            if tell
                .send(Asked {
                    what,
                    mode,
                    released,
                })
                .is_err()
            {
                return;
            }
        }
    }

    fn announce(connection: &Connection, to: Option<&str>, sleeping: bool) {
        zbus::block_on(async {
            connection
                .emit_signal(to, LOGIND_PATH, MANAGER, "PrepareForSleep", &sleeping)
                .await
                .unwrap();
            connection
                .call_method(Some(BUS), BUS_PATH, Some(BUS), "GetId", &())
                .await
                .unwrap();
        });
    }

    fn stranger(bus: &Bus) -> Connection {
        zbus::block_on(async {
            Builder::address(bus.address().as_str())
                .build()
                .await
                .unwrap()
        })
    }

    fn listener(address: String) -> Receiver<Notice> {
        let (tell, notices) = channel();
        start(Some(address), move |notice| tell.send(notice).is_ok()).unwrap();
        notices
    }

    fn heard(notices: &Receiver<Notice>) -> Notice {
        notices
            .recv_timeout(SOON)
            .expect("the listener stayed silent")
    }

    fn held(asked: &Asked) -> bool {
        asked.released.recv_timeout(A_MOMENT) == Err(RecvTimeoutError::Timeout)
    }

    #[test]
    fn logind_waits_for_bach_until_the_lock_from_the_sleep_notice_is_dropped() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus);
        let notices = listener(bus.address());
        assert!(matches!(heard(&notices), Notice::Listening));
        let first = logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        assert_eq!(
            (first.what.as_str(), first.mode.as_str()),
            ("sleep", "delay")
        );
        assert!(held(&first));

        logind.announce(true);
        let Notice::Sleeping(Some(lock)) = heard(&notices) else {
            panic!("the sleep notice came without the lock");
        };
        assert!(held(&first));
        assert!(logind.asked.recv_timeout(A_MOMENT).is_err());
        drop(lock);
        first.released.recv_timeout(SOON).unwrap();

        logind.announce(false);
        assert!(matches!(heard(&notices), Notice::Woke));
        let second = logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        assert!(held(&second));
        logind.announce(true);
        assert!(matches!(heard(&notices), Notice::Sleeping(Some(_))));
        second.released.recv_timeout(SOON).unwrap();
    }

    #[test]
    fn a_sleep_notice_from_anyone_but_logind_is_ignored() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus);
        let notices = listener(bus.address());
        assert!(matches!(heard(&notices), Notice::Listening));
        logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        let bach = bach(&bus, &[&logind.connection]);
        assert_eq!(bach.len(), 2);

        let stranger = stranger(&bus);
        announce(&stranger, None, true);
        for name in &bach {
            announce(&stranger, Some(name.as_str()), true);
        }
        logind.announce(false);
        assert!(matches!(heard(&notices), Notice::Woke));
        assert!(notices.recv_timeout(A_MOMENT).is_err());

        for name in &bach {
            announce(&logind.connection, Some(name.as_str()), true);
        }
        assert!(matches!(heard(&notices), Notice::Sleeping(_)));
        assert!(notices.recv_timeout(A_MOMENT).is_err());
    }

    #[test]
    fn a_refused_wait_is_reported_and_the_notices_still_arrive() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus);
        logind.refuses.store(true, Ordering::Relaxed);
        let notices = listener(bus.address());
        assert!(matches!(heard(&notices), Notice::Listening));
        assert!(matches!(heard(&notices), Notice::Unprotected(_)));

        logind.announce(true);
        assert!(matches!(heard(&notices), Notice::Sleeping(None)));
        logind.announce(false);
        assert!(matches!(heard(&notices), Notice::Woke));
        assert!(matches!(heard(&notices), Notice::Unprotected(_)));
        logind.refuses.store(false, Ordering::Relaxed);
        logind.announce(false);
        assert!(matches!(heard(&notices), Notice::Woke));
        logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        logind.announce(true);
        assert!(matches!(heard(&notices), Notice::Sleeping(Some(_))));
    }

    #[test]
    fn without_the_bus_bach_says_so_once_and_keeps_trying() {
        let folder = folder();
        let notices = listener(address(&folder));
        assert!(matches!(heard(&notices), Notice::Deaf(_)));

        let mut bus = Bus::start(folder);
        let logind = FakeLogind::start(&bus);
        assert!(matches!(heard(&notices), Notice::Listening));
        logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        logind.announce(true);
        assert!(matches!(heard(&notices), Notice::Sleeping(Some(_))));

        bus.stop();
        assert!(matches!(heard(&notices), Notice::Deaf(_)));
        assert!(notices.recv_timeout(Duration::from_secs(4)).is_err());
    }

    #[test]
    fn logind_leaving_after_a_sleep_notice_is_reported_though_the_bus_stays() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus);
        let notices = listener(bus.address());
        assert!(matches!(heard(&notices), Notice::Listening));
        let first = logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        logind.announce(true);
        assert!(matches!(heard(&notices), Notice::Sleeping(Some(_))));
        logind.leave();
        assert!(matches!(heard(&notices), Notice::Deaf(_)));
        first.released.recv_timeout(SOON).unwrap();

        let again = FakeLogind::start(&bus);
        assert!(matches!(heard(&notices), Notice::Listening));
        let second = again.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        assert!(held(&second));
        again.announce(true);
        assert!(matches!(heard(&notices), Notice::Sleeping(Some(_))));
        again.leave();
        assert!(matches!(heard(&notices), Notice::Deaf(_)));
        second.released.recv_timeout(SOON).unwrap();
    }

    #[test]
    fn a_lock_from_a_logind_that_left_is_not_kept() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus);
        let notices = listener(bus.address());
        assert!(matches!(heard(&notices), Notice::Listening));
        let first = logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        logind.leave();
        assert!(matches!(heard(&notices), Notice::Deaf(_)));
        assert!(notices.recv_timeout(A_MOMENT).is_err());
        first.released.recv_timeout(SOON).unwrap();
    }

    #[test]
    fn a_logind_that_arrives_later_is_asked_to_wait_as_soon_as_it_is_there() {
        let bus = Bus::start(folder());
        let notices = listener(bus.address());
        assert!(matches!(heard(&notices), Notice::Deaf(_)));
        assert!(notices.recv_timeout(A_MOMENT).is_err());

        let logind = FakeLogind::start(&bus);
        assert!(matches!(heard(&notices), Notice::Listening));
        let asked = logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        assert!(held(&asked));
        logind.announce(true);
        assert!(matches!(heard(&notices), Notice::Sleeping(Some(_))));
    }

    #[test]
    fn a_claim_that_logind_left_is_believed_only_from_the_bus_itself() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus);
        let notices = listener(bus.address());
        assert!(matches!(heard(&notices), Notice::Listening));
        let asked = logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        let owner = logind.connection.unique_name().unwrap().to_string();

        let stranger = stranger(&bus);
        let bach = bach(&bus, &[&logind.connection, &stranger]);
        assert_eq!(bach.len(), 2);
        zbus::block_on(async {
            for name in bach {
                stranger
                    .emit_signal(
                        Some(name.as_str()),
                        BUS_PATH,
                        BUS,
                        "NameOwnerChanged",
                        &(LOGIND, owner.as_str(), ""),
                    )
                    .await
                    .unwrap();
            }
            stranger
                .call_method(Some(BUS), BUS_PATH, Some(BUS), "GetId", &())
                .await
                .unwrap();
        });
        assert!(notices.recv_timeout(A_MOMENT).is_err());
        assert!(held(&asked));
    }

    #[test]
    fn an_arrival_the_first_look_already_saw_does_not_cost_the_lock() {
        let bus = Bus::start(folder());
        let (connection, signals, owners) =
            zbus::block_on(open(Some(bus.address().as_str()))).unwrap();
        let logind = FakeLogind::start(&bus);
        logind.announce(true);
        zbus::block_on(async {
            connection
                .call_method(Some(BUS), BUS_PATH, Some(BUS), "GetId", &())
                .await
                .unwrap();
        });
        let (tell, notices) = channel();
        std::thread::spawn(move || {
            let tell = move |notice| tell.send(notice).is_ok();
            zbus::block_on(async {
                let first = owner(&connection).await.unwrap();
                follow(&connection, signals, owners, first, &tell).await
            });
        });

        assert!(matches!(heard(&notices), Notice::Listening));
        let asked = logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        let Notice::Sleeping(Some(lock)) = heard(&notices) else {
            panic!("the sleep notice came without the lock");
        };
        assert!(held(&asked));
        assert!(logind.asked.recv_timeout(A_MOMENT).is_err());
        assert!(notices.recv_timeout(A_MOMENT).is_err());
        drop(lock);
        asked.released.recv_timeout(SOON).unwrap();
    }

    #[test]
    fn the_wait_is_asked_of_the_logind_bach_looked_up_and_not_of_one_that_took_its_place() {
        let bus = Bus::start(folder());
        let first = FakeLogind::start(&bus);
        let (tell, notices) = channel();
        let (looked, seen) = channel();
        let (swap, swapped) = channel::<()>();
        let address = bus.address();
        std::thread::spawn(move || {
            let tell = move |notice| tell.send(notice).is_ok();
            listen(
                Some(address.as_str()),
                &tell,
                async |connection| {
                    let found = owner(connection).await;
                    let _ = looked.send(());
                    let _ = swapped.recv_timeout(SOON);
                    found
                },
                std::thread::sleep,
            );
        });
        seen.recv_timeout(SOON).unwrap();
        first.leave();
        let second = FakeLogind::start(&bus);
        swap.send(()).unwrap();

        assert!(matches!(heard(&notices), Notice::Listening));
        let stale = first.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        assert!(matches!(heard(&notices), Notice::Deaf(_)));
        stale.released.recv_timeout(SOON).unwrap();
        assert!(matches!(heard(&notices), Notice::Listening));
        let granted = second.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        second.announce(true);
        let Notice::Sleeping(Some(lock)) = heard(&notices) else {
            panic!("the sleep notice came without the lock");
        };
        assert!(held(&granted));
        assert!(second.asked.recv_timeout(A_MOMENT).is_err());
        assert!(notices.recv_timeout(A_MOMENT).is_err());
        drop(lock);
        granted.released.recv_timeout(SOON).unwrap();
    }

    #[test]
    fn a_logind_that_vanished_before_it_was_asked_is_reported_and_the_next_one_is_asked() {
        let bus = Bus::start(folder());
        let first = FakeLogind::start(&bus);
        let (tell, notices) = channel();
        let (looked, seen) = channel();
        let (swap, swapped) = channel::<()>();
        let address = bus.address();
        std::thread::spawn(move || {
            let tell = move |notice| tell.send(notice).is_ok();
            listen(
                Some(address.as_str()),
                &tell,
                async |connection| {
                    let found = owner(connection).await;
                    let _ = looked.send(());
                    let _ = swapped.recv_timeout(SOON);
                    found
                },
                std::thread::sleep,
            );
        });
        seen.recv_timeout(SOON).unwrap();
        first.vanish();
        swap.send(()).unwrap();

        assert!(matches!(heard(&notices), Notice::Listening));
        assert!(matches!(heard(&notices), Notice::Unprotected(_)));
        assert!(matches!(heard(&notices), Notice::Deaf(_)));
        assert!(notices.recv_timeout(A_MOMENT).is_err());

        let second = FakeLogind::start(&bus);
        assert!(matches!(heard(&notices), Notice::Listening));
        let granted = second.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        second.announce(true);
        let Notice::Sleeping(Some(_lock)) = heard(&notices) else {
            panic!("the sleep notice came without the lock");
        };
        assert!(held(&granted));
        assert!(second.asked.recv_timeout(A_MOMENT).is_err());
    }

    fn bach(bus: &Bus, others: &[&Connection]) -> Vec<String> {
        let asker = stranger(bus);
        let others: Vec<String> = others
            .iter()
            .copied()
            .chain([&asker])
            .map(|other| other.unique_name().unwrap().to_string())
            .collect();
        let names: Vec<String> = zbus::block_on(async {
            asker
                .call_method(Some(BUS), BUS_PATH, Some(BUS), "ListNames", &())
                .await
                .unwrap()
                .body()
                .deserialize()
                .unwrap()
        });
        names
            .into_iter()
            .filter(|name| name.starts_with(':') && !others.contains(name))
            .collect()
    }

    fn flood(bus: &Bus, logind: &Connection) {
        let stranger = stranger(bus);
        let owner = logind.unique_name().unwrap().to_string();
        let targets = bach(bus, &[logind, &stranger]);
        assert_eq!(targets.len(), 2);
        zbus::block_on(async {
            for name in targets.iter().cycle().take(80) {
                stranger
                    .emit_signal(
                        Some(name.as_str()),
                        LOGIND_PATH,
                        MANAGER,
                        "PrepareForSleep",
                        &true,
                    )
                    .await
                    .unwrap();
                stranger
                    .emit_signal(
                        Some(name.as_str()),
                        BUS_PATH,
                        BUS,
                        "NameOwnerChanged",
                        &(LOGIND, owner.as_str(), ""),
                    )
                    .await
                    .unwrap();
            }
            stranger
                .call_method(Some(BUS), BUS_PATH, Some(BUS), "GetId", &())
                .await
                .unwrap();
        });
    }

    #[test]
    fn a_flood_of_forged_notices_does_not_keep_logind_s_answer_from_bach() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus);
        logind.stalls.store(true, Ordering::Relaxed);
        let notices = listener(bus.address());
        assert!(matches!(heard(&notices), Notice::Listening));
        let go = logind.stalled.recv_timeout(SOON).unwrap();
        flood(&bus, &logind.connection);
        logind.stalls.store(false, Ordering::Relaxed);
        go.send(()).unwrap();

        let asked = logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        logind.announce(true);
        let Notice::Sleeping(Some(_lock)) = heard(&notices) else {
            panic!("the answer from logind did not reach Bach");
        };
        assert!(held(&asked));
        assert!(notices.recv_timeout(A_MOMENT).is_err());
    }

    #[test]
    fn news_about_logind_s_name_from_anyone_but_the_bus_is_not_even_queued() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus);
        let (asking, mut signals, mut owners) =
            zbus::block_on(open(Some(bus.address().as_str()))).unwrap();
        let stranger = stranger(&bus);
        let targets = bach(&bus, &[&stranger, &logind.connection]);
        assert_eq!(targets.len(), 2);
        zbus::block_on(async {
            for name in targets.iter().cycle().take(80) {
                stranger
                    .emit_signal(
                        Some(name.as_str()),
                        BUS_PATH,
                        BUS,
                        "NameOwnerChanged",
                        &(LOGIND, ":1.999", ""),
                    )
                    .await
                    .unwrap();
            }
        });
        for name in &targets {
            announce(&stranger, Some(name.as_str()), true);
        }
        std::thread::sleep(A_MOMENT);
        zbus::block_on(asking.clone().close()).unwrap();

        let order: Vec<String> = zbus::block_on(async {
            let mut order = Vec::new();
            for _ in 0..2 {
                order.push(match next(&asking, &mut signals, &mut owners).await {
                    Heard::Sleep(_) => "a sleep notice".to_string(),
                    Heard::Owner(_) => "news about logind's name".to_string(),
                    Heard::End(why) => why,
                });
            }
            order
        });
        assert_eq!(order, ["a sleep notice", ASKING_CLOSED]);
    }

    #[test]
    fn losing_the_connection_for_questions_ends_the_listening_so_that_both_are_opened_again() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus);
        let (asking, signals, owners) = zbus::block_on(open(Some(bus.address().as_str()))).unwrap();
        let (tell, notices) = channel();
        let (done, ended) = channel();
        let theirs = asking.clone();
        std::thread::spawn(move || {
            let tell = move |notice| tell.send(notice).is_ok();
            let end = zbus::block_on(async {
                let first = owner(&theirs).await.unwrap();
                follow(&theirs, signals, owners, first, &tell).await
            });
            let _ = done.send(matches!(end, End::Lost(_)));
        });
        assert!(matches!(heard(&notices), Notice::Listening));
        let asked = logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        assert!(ended.recv_timeout(A_MOMENT).is_err());

        zbus::block_on(asking.close()).unwrap();
        assert!(ended.recv_timeout(SOON).unwrap());
        asked.released.recv_timeout(SOON).unwrap();
    }

    #[test]
    fn a_failed_first_look_for_logind_is_tried_again_and_does_not_count_as_absence() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus);
        let (tell, notices) = channel();
        let looks = Arc::new(AtomicU32::new(0));
        let looked = looks.clone();
        let address = bus.address();
        std::thread::spawn(move || {
            let tell = move |notice| tell.send(notice).is_ok();
            listen(
                Some(address.as_str()),
                &tell,
                async |connection| {
                    if looked.fetch_add(1, Ordering::Relaxed) == 0 {
                        return Err("the bus did not answer".to_string());
                    }
                    owner(connection).await
                },
                std::thread::sleep,
            );
        });

        let Notice::Deaf(why) = heard(&notices) else {
            panic!("a failed look was not reported");
        };
        assert_eq!(why, "the bus did not answer");
        assert!(matches!(heard(&notices), Notice::Listening));
        assert_eq!(looks.load(Ordering::Relaxed), 2);
        let asked = logind.asked();
        assert!(matches!(heard(&notices), Notice::Protected));
        assert!(held(&asked));
        logind.announce(true);
        assert!(matches!(heard(&notices), Notice::Sleeping(Some(_))));
        assert!(logind.asked.recv_timeout(A_MOMENT).is_err());
        assert!(notices.recv_timeout(A_MOMENT).is_err());
    }

    fn waits() -> (
        impl FnMut(Duration) + Send,
        Receiver<Duration>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (asks, asked) = channel();
        let (over, ended) = channel();
        let rest = move |wait| {
            let _ = asks.send(wait);
            while ended.recv().is_err() {
                std::thread::park();
            }
        };
        (rest, asked, over)
    }

    #[test]
    fn a_look_that_keeps_failing_is_reported_once_and_tried_less_and_less_often() {
        let bus = Bus::start(folder());
        let _logind = FakeLogind::start(&bus);
        let (tell, notices) = channel();
        let looks = Arc::new(AtomicU32::new(0));
        let looked = looks.clone();
        let address = bus.address();
        let (rest, waited, over) = waits();
        std::thread::spawn(move || {
            let tell = move |notice| tell.send(notice).is_ok();
            let look = async |_: &Connection| {
                looked.fetch_add(1, Ordering::Relaxed);
                Err("the bus did not answer".to_string())
            };
            listen(Some(address.as_str()), &tell, look, rest);
        });

        assert!(matches!(heard(&notices), Notice::Deaf(_)));
        for (seconds, tried) in [1, 2, 4, 8, 16, 32, 60, 60].into_iter().zip(1..) {
            let wait = waited.recv_timeout(SOON).unwrap();
            assert_eq!(wait, Duration::from_secs(seconds));
            assert_eq!(looks.load(Ordering::Relaxed), tried);
            over.send(()).unwrap();
        }
        waited.recv_timeout(SOON).unwrap();
        assert!(notices.try_recv().is_err());
    }

    #[test]
    fn after_bach_heard_logind_again_the_next_loss_is_retried_quickly_and_reported() {
        let folder = folder();
        let mut bus = Bus::start(folder.clone());
        let logind = FakeLogind::start(&bus);
        let (tell, notices) = channel();
        let looks = Arc::new(AtomicU32::new(0));
        let looked = looks.clone();
        let address = bus.address();
        let (rest, waited, over) = waits();
        std::thread::spawn(move || {
            let tell = move |notice| tell.send(notice).is_ok();
            let look = async |connection: &Connection| {
                if looked.fetch_add(1, Ordering::Relaxed) < 2 {
                    return Err("the bus did not answer".to_string());
                }
                owner(connection).await
            };
            listen(Some(address.as_str()), &tell, look, rest);
        });
        assert!(matches!(heard(&notices), Notice::Deaf(_)));
        for wait in [FIRST_RETRY, FIRST_RETRY * 2] {
            assert_eq!(waited.recv_timeout(SOON).unwrap(), wait);
            over.send(()).unwrap();
        }
        assert!(matches!(heard(&notices), Notice::Listening));
        assert!(matches!(heard(&notices), Notice::Protected));
        assert_eq!(looks.load(Ordering::Relaxed), 3);
        logind.announce(true);
        assert!(matches!(heard(&notices), Notice::Sleeping(Some(_))));

        bus.stop();
        assert!(matches!(heard(&notices), Notice::Deaf(_)));
        assert_eq!(
            waited.recv_timeout(SOON).unwrap(),
            FIRST_RETRY,
            "the retry after a new loss starts from the shortest wait"
        );
        std::fs::remove_file(folder.join("bus")).unwrap();
        let again = Bus::start(folder);
        let _logind = FakeLogind::start(&again);
        over.send(()).unwrap();
        assert!(matches!(heard(&notices), Notice::Listening));
    }

    #[test]
    fn only_the_answer_that_nobody_owns_the_name_means_logind_is_absent() {
        let nobody = zbus::fdo::Error::NameHasNoOwner("nobody".to_string());
        assert_eq!(answered(Err(nobody.into())), Ok(None));
        assert_eq!(
            answered(Ok(":1.7".to_string())),
            Ok(Some(":1.7".to_string()))
        );
        let silent = zbus::fdo::Error::NoReply("too late".to_string());
        assert!(answered(Err(silent.into())).is_err());
        let late = zbus::fdo::Error::Timeout("too late".to_string());
        assert!(answered(Err(late.into())).is_err());
        let refused = zbus::fdo::Error::AccessDenied("no".to_string());
        assert!(answered(Err(refused.into())).is_err());
        assert!(answered(Err(zbus::Error::InvalidReply)).is_err());
        assert!(
            answered(Err(zbus::Error::InputOutput(Arc::new(
                std::io::Error::other("gone")
            ))))
            .is_err()
        );
    }

    #[test]
    fn the_bus_s_own_answer_that_logind_is_absent_is_understood() {
        let bus = Bus::start(folder());
        let connection = stranger(&bus);
        assert_eq!(zbus::block_on(owner(&connection)), Ok(None));
        let logind = FakeLogind::start(&bus);
        let name = logind.connection.unique_name().unwrap().to_string();
        assert_eq!(zbus::block_on(owner(&connection)), Ok(Some(name)));
    }

    #[test]
    fn only_the_bus_itself_is_believed_about_who_owns_logind_s_name() {
        let came = Some(Some(":1.8".to_string()));
        assert_eq!(next_owner(BUS, LOGIND, None, "", ":1.8"), came);
        assert_eq!(
            next_owner(BUS, LOGIND, Some(":1.7"), ":1.7", ""),
            Some(None)
        );
        assert_eq!(next_owner(BUS, LOGIND, Some(":1.7"), ":1.7", ":1.8"), came);
        assert_eq!(next_owner(":1.9", LOGIND, Some(":1.7"), ":1.7", ""), None);
        assert_eq!(next_owner(":1.9", LOGIND, None, "", ":1.8"), None);
        assert_eq!(
            next_owner(BUS, "org.example.Other", Some(":1.7"), ":1.7", ""),
            None
        );
    }

    #[test]
    fn news_about_logind_s_name_that_is_already_known_changes_nothing() {
        assert_eq!(next_owner(BUS, LOGIND, Some(":1.8"), "", ":1.8"), None);
        assert_eq!(next_owner(BUS, LOGIND, Some(":1.8"), ":1.7", ""), None);
        assert_eq!(next_owner(BUS, LOGIND, None, ":1.7", ""), None);
        assert_eq!(next_owner(BUS, LOGIND, Some(":1.8"), ":1.8", ":1.8"), None);
    }

    #[test]
    fn only_the_owner_of_logind_s_name_is_believed() {
        assert!(from_logind(":1.7", ":1.7"));
        assert!(!from_logind(":1.8", ":1.7"));
        assert!(!from_logind(LOGIND, LOGIND));
        assert!(!from_logind("", ""));
    }
}

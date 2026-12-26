use std::future::poll_fn;
use std::os::fd::OwnedFd;
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};
use std::time::Duration;

use zbus::export::futures_core::Stream;
use zbus::{Connection, MessageStream, OwnedVariant};

use super::logind::{
    self, ASKING_CLOSED, FIRST_RETRY, LOGIND_PATH, LONGEST_RETRY, MANAGER, PROPERTIES,
};

const WHY: &str = "a monitor is plugged in, and Bach may switch it off for a while";
const DOCKED: &str = "HandleLidSwitchDocked";
const IGNORED: &str = "ignore";
const KEPT: &str =
    "logind leaves a closed lid alone while a monitor beside the laptop's own is plugged in";

#[derive(Debug, PartialEq, Eq)]
pub enum Notice {
    Held,
    LeftTo(String),
    Failed(String),
}

impl Notice {
    pub fn shown(&self) -> String {
        match self {
            Notice::Held => KEPT.to_string(),
            Notice::LeftTo(action) => format!(
                "logind's settings say `{action}` for a closed lid while a monitor is plugged in, so Bach leaves the lid to logind"
            ),
            Notice::Failed(why) => format!(
                "{why}; with the lid closed the machine may go to sleep when the screens go off; Bach asks again"
            ),
        }
    }
}

#[derive(Default)]
pub struct Lid {
    said: Option<bool>,
    docked: bool,
    told: Docked,
    logind_hears: bool,
    dark: bool,
}

impl Lid {
    pub fn is_there(&mut self) {
        self.said.get_or_insert(false);
    }

    pub fn is(&mut self, closed: bool) {
        self.said = Some(closed);
    }

    pub fn said(&mut self) -> Option<bool> {
        self.said.take()
    }

    pub fn first_docked(&mut self, docked: bool) -> Option<Docked> {
        if docked == std::mem::replace(&mut self.docked, docked) {
            return None;
        }
        self.told.is(docked);
        let first = docked && !std::mem::replace(&mut self.logind_hears, true);
        first.then(|| self.told.clone())
    }

    pub fn goes_dark(&mut self, dark: bool) -> bool {
        !std::mem::replace(&mut self.dark, dark) && dark
    }
}

#[derive(Default)]
struct Wanted {
    docked: bool,
    waker: Option<Waker>,
}

#[derive(Clone, Default)]
pub struct Docked(Arc<Mutex<Wanted>>);

impl Docked {
    pub fn is(&self, docked: bool) {
        let waker = {
            let mut wanted = self.held();
            wanted.docked = docked;
            wanted.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    fn now(&self) -> bool {
        self.held().docked
    }

    fn changed_from(&self, docked: bool, waker: &Waker) -> bool {
        let mut wanted = self.held();
        wanted.waker = Some(waker.clone());
        wanted.docked != docked
    }

    fn held(&self) -> MutexGuard<'_, Wanted> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

enum End {
    Lost(String),
    Unwanted,
}

enum Answer {
    Lock { _held: OwnedFd },
    LeftTo(String),
}

pub fn start<T>(address: Option<String>, docked: Docked, tell: T) -> Result<(), String>
where
    T: Fn(Notice) -> bool + Send + 'static,
{
    std::thread::Builder::new()
        .name("bach-lid".to_string())
        .spawn(move || serve(address.as_deref(), &docked, &tell, std::thread::sleep))
        .map(drop)
        .map_err(|e| format!("cannot start the thread that talks to logind about the lid: {e}"))
}

fn serve(
    address: Option<&str>,
    docked: &Docked,
    tell: &impl Fn(Notice) -> bool,
    mut rest: impl FnMut(Duration),
) {
    let mut wait = FIRST_RETRY;
    let mut reported = false;
    loop {
        let mut answered = false;
        match zbus::block_on(follow(address, docked, tell, &mut answered)) {
            End::Unwanted => return,
            End::Lost(why) => {
                if answered {
                    wait = FIRST_RETRY;
                    reported = false;
                }
                if !reported && !tell(Notice::Failed(why)) {
                    return;
                }
                reported = true;
            }
        }
        rest(wait);
        wait = wait.saturating_mul(2).min(LONGEST_RETRY);
    }
}

async fn follow(
    address: Option<&str>,
    docked: &Docked,
    tell: &impl Fn(Notice) -> bool,
    answered: &mut bool,
) -> End {
    let (asking, mut owners, mut owner) = match opened(address).await {
        Ok(opened) => opened,
        Err(why) => return End::Lost(why),
    };
    let mut answer = None;
    loop {
        let wanted = docked.now();
        if !wanted {
            answer = None;
        } else if answer.is_none()
            && let Some(logind) = owner.as_deref()
        {
            let notice = match asked(&asking, logind).await {
                Ok(new) => {
                    let notice = match &new {
                        Answer::Lock { .. } => Notice::Held,
                        Answer::LeftTo(action) => Notice::LeftTo(action.clone()),
                    };
                    answer = Some(new);
                    notice
                }
                Err(why) => return End::Lost(why),
            };
            *answered = true;
            if !tell(notice) {
                return End::Unwanted;
            }
        }
        match next(&asking, &mut owners, docked, wanted).await {
            Ok(None) => {}
            Ok(Some(message)) => {
                if let Some(next) = logind::changed(&message, owner.as_deref()) {
                    owner = next;
                    answer = None;
                }
            }
            Err(why) => return End::Lost(why),
        }
    }
}

async fn opened(
    address: Option<&str>,
) -> Result<(Connection, MessageStream, Option<String>), String> {
    let listening = logind::connect(address).await?;
    let asking = logind::connect(address).await?;
    let owners = logind::owners(&listening).await?;
    let owner = logind::owner(&asking).await?;
    Ok((asking, owners, owner))
}

async fn next(
    asking: &Connection,
    owners: &mut MessageStream,
    docked: &Docked,
    wanted: bool,
) -> Result<Option<zbus::Message>, String> {
    let mut closed = pin!(asking.closed());
    poll_fn(|context| {
        if let Poll::Ready(item) = Pin::new(&mut *owners).poll_next(context) {
            return Poll::Ready(logind::arrived(item).map(Some));
        }
        if closed.as_mut().poll(context).is_ready() {
            return Poll::Ready(Err(ASKING_CLOSED.to_string()));
        }
        if docked.changed_from(wanted, context.waker()) {
            return Poll::Ready(Ok(None));
        }
        Poll::Pending
    })
    .await
}

async fn asked(asking: &Connection, logind: &str) -> Result<Answer, String> {
    let action = asking
        .call_method(
            Some(logind),
            LOGIND_PATH,
            Some(PROPERTIES),
            "Get",
            &(MANAGER, DOCKED),
        )
        .await
        .and_then(|reply| reply.body().deserialize::<OwnedVariant>())
        .and_then(String::try_from)
        .map_err(|e| {
            format!("logind did not say what a closed lid does while a monitor is plugged in: {e}")
        })?;
    if action != IGNORED {
        return Ok(Answer::LeftTo(action));
    }
    logind::inhibit(asking, logind, ("handle-lid-switch", WHY, "block"))
        .await
        .map(|held| Answer::Lock { _held: held })
        .map_err(|e| format!("logind does not leave the closed lid to Bach: {e}"))
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::sync::mpsc::{Receiver, Sender, channel};

    use zbus::Message;
    use zbus::connection::Builder;

    use super::*;
    use crate::backend::logind::LOGIND;
    use crate::backend::test_bus::{Bus, folder};

    const SOON: Duration = Duration::from_secs(10);
    const A_MOMENT: Duration = Duration::from_millis(300);

    struct Asked {
        what: String,
        mode: String,
        released: Receiver<()>,
    }

    impl Asked {
        fn is_held(&self) -> bool {
            self.released.recv_timeout(A_MOMENT).is_err()
        }
    }

    #[derive(Default)]
    struct Settings {
        docked: String,
        refuses: bool,
    }

    struct FakeLogind {
        connection: Connection,
        asked: Receiver<Asked>,
        settings: Arc<Mutex<Settings>>,
    }

    impl FakeLogind {
        fn start(bus: &Bus, docked: &str) -> FakeLogind {
            let (connection, calls) = zbus::block_on(async {
                let connection = Builder::address(bus.address().as_str())
                    .build()
                    .await
                    .unwrap();
                let calls = MessageStream::from(&connection);
                connection.request_name(LOGIND).await.unwrap();
                (connection, calls)
            });
            let settings = Arc::new(Mutex::new(Settings {
                docked: docked.to_string(),
                refuses: false,
            }));
            let (tell, asked) = channel();
            let (serving, rules) = (connection.clone(), settings.clone());
            std::thread::spawn(move || zbus::block_on(answers(serving, calls, tell, rules)));
            FakeLogind {
                connection,
                asked,
                settings,
            }
        }

        fn asked(&self) -> Asked {
            self.asked.recv_timeout(SOON).unwrap()
        }

        fn is_quiet(&self) -> bool {
            self.asked.recv_timeout(A_MOMENT).is_err()
        }

        fn refuses(&self, refuses: bool) {
            self.settings.lock().unwrap().refuses = refuses;
        }

        fn comes_back(&self) {
            zbus::block_on(async {
                self.connection.release_name(LOGIND).await.unwrap();
                self.connection.request_name(LOGIND).await.unwrap();
            });
        }
    }

    async fn answers(
        connection: Connection,
        mut calls: MessageStream,
        tell: Sender<Asked>,
        settings: Arc<Mutex<Settings>>,
    ) {
        while let Some(Ok(call)) = poll_fn(|context| Pin::new(&mut calls).poll_next(context)).await
        {
            let member = call.header().member().map(ToString::to_string);
            match member.as_deref() {
                Some("Get") => {
                    let asked: (String, String) = call.body().deserialize().unwrap();
                    assert_eq!(asked, (MANAGER.to_string(), DOCKED.to_string()));
                    let docked = settings.lock().unwrap().docked.clone();
                    let answer = zbus::Variant::from(docked);
                    connection.reply(&call.header(), &answer).await.unwrap();
                }
                Some("Inhibit") => gives_a_lock(&connection, &call, &tell, &settings).await,
                _ => {}
            }
        }
    }

    async fn gives_a_lock(
        connection: &Connection,
        call: &Message,
        tell: &Sender<Asked>,
        settings: &Mutex<Settings>,
    ) {
        if settings.lock().unwrap().refuses {
            let denied = "org.freedesktop.DBus.Error.AccessDenied";
            connection
                .reply_error(&call.header(), denied, &"no")
                .await
                .unwrap();
            return;
        }
        let (what, _who, _why, mode): (String, String, String, String) =
            call.body().deserialize().unwrap();
        let (mut reader, writer) = std::io::pipe().unwrap();
        let lock = zbus::OwnedFd::from(OwnedFd::from(writer));
        connection.reply(&call.header(), &lock).await.unwrap();
        drop(lock);
        let (gone, released) = channel();
        std::thread::spawn(move || {
            let _ = reader.read_to_end(&mut Vec::new());
            let _ = gone.send(());
        });
        let _ = tell.send(Asked {
            what,
            mode,
            released,
        });
    }

    fn asks(bus: &Bus) -> (Docked, Receiver<Notice>) {
        let docked = Docked::default();
        let (tell, notices) = channel();
        let address = Some(bus.address());
        start(address, docked.clone(), move |notice| {
            tell.send(notice).is_ok()
        })
        .unwrap();
        (docked, notices)
    }

    #[test]
    fn logind_leaves_the_lid_alone_as_long_as_a_monitor_is_plugged_in() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "ignore");
        let (docked, notices) = asks(&bus);
        assert!(logind.is_quiet());
        docked.is(true);
        let first = logind.asked();
        assert_eq!(
            (first.what.as_str(), first.mode.as_str()),
            ("handle-lid-switch", "block")
        );
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Held));
        docked.is(true);
        assert!(first.is_held());
        assert!(logind.is_quiet());
        docked.is(false);
        first.released.recv_timeout(SOON).unwrap();
        docked.is(true);
        assert!(logind.asked().is_held());
    }

    #[test]
    fn a_person_who_told_logind_what_a_closed_lid_does_at_the_dock_gets_that() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "lock");
        let (docked, notices) = asks(&bus);
        docked.is(true);
        assert_eq!(
            notices.recv_timeout(SOON),
            Ok(Notice::LeftTo("lock".to_string()))
        );
        assert!(logind.is_quiet());
    }

    #[test]
    fn a_logind_that_comes_back_is_asked_again() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "ignore");
        let (docked, _notices) = asks(&bus);
        docked.is(true);
        let first = logind.asked();
        logind.comes_back();
        assert!(logind.asked().is_held());
        first.released.recv_timeout(SOON).unwrap();
    }

    #[test]
    fn a_logind_that_refuses_is_asked_again_and_that_is_said_once() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "ignore");
        logind.refuses(true);
        let (docked, notices) = asks(&bus);
        docked.is(true);
        assert!(matches!(
            notices.recv_timeout(SOON),
            Ok(Notice::Failed(why)) if why.starts_with("logind does not leave the closed lid to Bach")
        ));
        assert!(notices.recv_timeout(Duration::from_millis(1_500)).is_err());
        logind.refuses(false);
        assert!(logind.asked().is_held());
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Held));
    }
}

use std::future::poll_fn;
use std::os::fd::OwnedFd;
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

use bach_config::{LidClosed, Settings};
use zbus::export::futures_core::Stream;
use zbus::{Connection, MessageStream, OwnedVariant};

use super::logind::{
    self, ASKING_CLOSED, FIRST_RETRY, LOGIND_PATH, LONGEST_RETRY, MANAGER, PROPERTIES,
};
use super::power::Supply;

const MAY_GO_DARK: &str = "a monitor is plugged in, and Bach may switch it off for a while";
const SETTINGS_SAY: &str = "its settings say what it does";
const OPENS_THE_MENU: &str = "a press opens the menu to log out or shut down";
const KEPT: &str =
    "logind leaves a closed lid alone while a monitor beside the laptop's own is plugged in";
const RESTS: Duration = Duration::from_secs(30);
const A_MONITOR_IS_FOUND_WITHIN: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Docked,
    Lid,
    PowerButton,
    Menu,
}

impl Wish {
    fn whose(self) -> &'static str {
        match self {
            Wish::Docked | Wish::Lid => "the lid",
            Wish::PowerButton | Wish::Menu => "the power button",
        }
    }

    fn only_where_logind_says(self) -> Option<(&'static str, &'static str)> {
        match self {
            Wish::Docked => Some(("HandleLidSwitchDocked", "ignore")),
            Wish::Menu => Some(("HandlePowerKey", "poweroff")),
            Wish::Lid | Wish::PowerButton => None,
        }
    }

    fn lock(self) -> (&'static str, &'static str, &'static str) {
        let (what, why) = match self {
            Wish::Docked => ("handle-lid-switch", MAY_GO_DARK),
            Wish::Lid => ("handle-lid-switch", SETTINGS_SAY),
            Wish::PowerButton => ("handle-power-key", SETTINGS_SAY),
            Wish::Menu => ("handle-power-key", OPENS_THE_MENU),
        };
        (what, why, "block")
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Notice {
    Held(Wish),
    LeftTo(Wish, String),
    Failed(Wish, String),
}

impl Notice {
    pub fn recorded(&self) -> String {
        match self {
            Notice::Failed(wish, _) => format!("logind does not leave {} to Bach", wish.whose()),
            Notice::Held(_) | Notice::LeftTo(..) => self.shown(),
        }
    }

    pub fn shown(&self) -> String {
        match self {
            Notice::Held(Wish::Docked) => KEPT.to_string(),
            Notice::Held(wish) => {
                let (_, why, _) = wish.lock();
                format!("logind leaves {} to Bach: {why}", wish.whose())
            }
            Notice::LeftTo(Wish::Docked, action) => format!(
                "logind's settings say `{action}` for a closed lid while a monitor is plugged in, so Bach leaves the lid to logind"
            ),
            Notice::LeftTo(wish, action) => format!(
                "logind's settings say `{action}` for {}, so Bach leaves it to logind",
                wish.whose()
            ),
            Notice::Failed(Wish::Docked, why) => format!(
                "{why}; with the lid closed the machine may go to sleep when the screens go off; Bach asks again"
            ),
            Notice::Failed(wish, why) => format!(
                "{why}; until then {} does what logind's settings say; Bach asks again",
                wish.whose()
            ),
        }
    }
}

#[derive(Default)]
pub struct Lid {
    said: Option<bool>,
    is_there: bool,
    dark: bool,
    does: Option<(LidClosed, LidClosed)>,
    rests_until: Option<Instant>,
    asked: Arc<AtomicBool>,
    asks: Asks,
}

impl Lid {
    pub fn takes(&mut self, settings: &Settings) {
        let (battery, charger) = (
            settings.lid_closed_on_battery,
            settings.lid_closed_on_charger,
        );
        self.calls_off();
        let sleeps = LidClosed::Sleep;
        self.does = (battery.is_some() || charger.is_some())
            .then(|| (battery.unwrap_or(sleeps), charger.unwrap_or(sleeps)));
    }

    pub fn is_there(&mut self) {
        self.is_there = true;
        self.said.get_or_insert(false);
    }

    pub fn is(&mut self, closed: bool) {
        self.is_there = true;
        self.said = Some(closed);
    }

    pub fn said(&mut self, now: Instant) -> Option<bool> {
        if self.said == Some(true) {
            self.waits_for_a_monitor(now);
        }
        self.said.take()
    }

    pub fn waits_for_a_monitor(&mut self, now: Instant) {
        self.calls_off();
        self.waits_until(now + A_MONITOR_IS_FOUND_WITHIN);
    }

    pub fn asks_logind(&mut self, docked: bool) -> Option<Wishes> {
        let ours = self.is_there && self.does.is_some();
        let wish = if ours {
            Some(Wish::Lid)
        } else {
            docked.then_some(Wish::Docked)
        };
        self.asks.wants(wish)
    }

    pub fn goes_dark(&mut self, dark: bool) -> bool {
        !std::mem::replace(&mut self.dark, dark) && dark
    }

    pub fn rests(&mut self, now: Instant) {
        self.waits_until(now + RESTS);
    }

    fn waits_until(&mut self, until: Instant) {
        self.rests_until = self.rests_until.max(Some(until));
    }

    fn calls_off(&self) {
        self.asked.store(false, Ordering::Relaxed);
    }

    pub fn still_wants_it(&self) -> impl Fn() -> bool + Send + 'static {
        let asked = self.asked.clone();
        move || asked.load(Ordering::Relaxed)
    }

    pub fn wants_sleep(&mut self, closed_alone: bool, now: Instant) -> Option<Supply> {
        if !closed_alone {
            self.calls_off();
        }
        let supply = match self.does? {
            (LidClosed::Sleep, LidClosed::Sleep) => Supply::Any,
            (LidClosed::Sleep, LidClosed::StayAwake) => Supply::Battery,
            (LidClosed::StayAwake, LidClosed::Sleep) => Supply::Charger,
            (LidClosed::StayAwake, LidClosed::StayAwake) => return None,
        };
        if !closed_alone || self.rests_until.is_some_and(|until| now < until) {
            return None;
        }
        self.rests(now);
        self.calls_off();
        self.asked = Arc::new(AtomicBool::new(true));
        Some(supply)
    }
}

#[derive(Default)]
pub struct Asks {
    wish: Option<Wish>,
    told: Wishes,
    began: bool,
}

impl Asks {
    pub fn wants(&mut self, wish: Option<Wish>) -> Option<Wishes> {
        if wish == std::mem::replace(&mut self.wish, wish) {
            return None;
        }
        self.told.is(wish);
        let first = wish.is_some() && !std::mem::replace(&mut self.began, true);
        first.then(|| self.told.clone())
    }

    pub fn are_granted(&self) -> bool {
        self.told.held().granted
    }
}

#[derive(Default)]
struct Wanted {
    wish: Option<Wish>,
    granted: bool,
    waker: Option<Waker>,
}

#[derive(Clone, Default)]
pub struct Wishes(Arc<Mutex<Wanted>>);

impl Wishes {
    fn is(&self, wish: Option<Wish>) {
        let waker = {
            let mut wanted = self.held();
            wanted.wish = wish;
            wanted.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    pub fn are_granted(&self, granted: bool) {
        self.held().granted = granted;
    }

    pub fn now(&self) -> Option<Wish> {
        self.held().wish
    }

    fn changed_from(&self, wish: Option<Wish>, waker: &Waker) -> bool {
        let mut wanted = self.held();
        wanted.waker = Some(waker.clone());
        wanted.wish != wish
    }

    fn held(&self) -> MutexGuard<'_, Wanted> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

enum Answer {
    Lock { _held: OwnedFd },
    LeftTo(String),
}

pub fn start<T>(address: Option<String>, wishes: Wishes, tell: T) -> Result<(), String>
where
    T: Fn(Notice) -> bool + Send + 'static,
{
    std::thread::Builder::new()
        .name("bach-handles".to_string())
        .spawn(move || serve(address.as_deref(), &wishes, &tell, std::thread::sleep))
        .map(drop)
        .map_err(|e| {
            format!("cannot start the thread that asks logind for the lid or the power button: {e}")
        })
}

fn serve(
    address: Option<&str>,
    wishes: &Wishes,
    tell: &impl Fn(Notice) -> bool,
    mut rest: impl FnMut(Duration),
) {
    let mut wait = FIRST_RETRY;
    let mut reported = None;
    loop {
        let mut answered = false;
        let Err(why) = zbus::block_on(follow(address, wishes, tell, &mut answered)) else {
            return;
        };
        wishes.are_granted(false);
        if answered {
            wait = FIRST_RETRY;
            reported = None;
        }
        if let Some(wish) = wishes.now()
            && reported.as_ref() != Some(&why)
        {
            if !tell(Notice::Failed(wish, why.clone())) {
                return;
            }
            reported = Some(why);
        }
        rest(wait);
        wait = wait.saturating_mul(2).min(LONGEST_RETRY);
    }
}

async fn follow(
    address: Option<&str>,
    wishes: &Wishes,
    tell: &impl Fn(Notice) -> bool,
    answered: &mut bool,
) -> Result<(), String> {
    let (asking, mut owners, mut owner) = opened(address).await?;
    let mut answer: Option<(Wish, Answer)> = None;
    loop {
        let wanted = wishes.now();
        if answer.as_ref().map(|(wish, _)| *wish) != wanted {
            answer = match wanted.zip(owner.as_deref()) {
                Some((wish, logind)) => Some((wish, asked(&asking, logind, wish).await?)),
                None => None,
            };
            wishes.are_granted(matches!(answer, Some((_, Answer::Lock { .. }))));
            let notice = match &answer {
                Some((wish, Answer::Lock { .. })) => Some(Notice::Held(*wish)),
                Some((wish, Answer::LeftTo(action))) => Some(Notice::LeftTo(*wish, action.clone())),
                None => None,
            };
            if let Some(notice) = notice {
                *answered = true;
                if !tell(notice) {
                    return Ok(());
                }
            }
        }
        if let Some(message) = next(&asking, &mut owners, wishes, wanted).await?
            && let Some(next) = logind::changed(&message, owner.as_deref())
        {
            owner = next;
            answer = None;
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
    wishes: &Wishes,
    wanted: Option<Wish>,
) -> Result<Option<zbus::Message>, String> {
    let mut closed = pin!(asking.closed());
    poll_fn(|context| {
        if let Poll::Ready(item) = Pin::new(&mut *owners).poll_next(context) {
            return Poll::Ready(logind::arrived(item).map(Some));
        }
        if closed.as_mut().poll(context).is_ready() {
            return Poll::Ready(Err(ASKING_CLOSED.to_string()));
        }
        if wishes.changed_from(wanted, context.waker()) {
            return Poll::Ready(Ok(None));
        }
        Poll::Pending
    })
    .await
}

async fn asked(asking: &Connection, logind: &str, wish: Wish) -> Result<Answer, String> {
    if let Some((setting, by_itself)) = wish.only_where_logind_says() {
        let action = setting_of(asking, logind, setting).await?;
        if action != by_itself {
            return Ok(Answer::LeftTo(action));
        }
    }
    logind::inhibit(asking, logind, wish.lock())
        .await
        .map(|held| Answer::Lock { _held: held })
        .map_err(|e| format!("logind does not leave {} to Bach: {e}", wish.whose()))
}

async fn setting_of(asking: &Connection, logind: &str, name: &str) -> Result<String, String> {
    asking
        .call_method(
            Some(logind),
            LOGIND_PATH,
            Some(PROPERTIES),
            "Get",
            &(MANAGER, name),
        )
        .await
        .and_then(|reply| reply.body().deserialize::<OwnedVariant>())
        .and_then(String::try_from)
        .map_err(|e| format!("logind did not say what its setting {name} is: {e}"))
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
    use Wish::{Docked, Lid as ByTheSettings, Menu, PowerButton};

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

    struct Settings {
        docked: String,
        button: String,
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
                button: "poweroff".to_string(),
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

        fn says_of_the_button(&self, does: &str) {
            self.settings.lock().unwrap().button = does.to_string();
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
                    let (of, name): (String, String) = call.body().deserialize().unwrap();
                    assert_eq!(of, MANAGER);
                    let says = match name.as_str() {
                        "HandleLidSwitchDocked" => settings.lock().unwrap().docked.clone(),
                        "HandlePowerKey" => settings.lock().unwrap().button.clone(),
                        _ => panic!("nobody asks logind for {name}"),
                    };
                    let answer = zbus::Variant::from(says);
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

    fn asks(bus: &Bus) -> (Wishes, Receiver<Notice>) {
        let wishes = Wishes::default();
        let (tell, notices) = channel();
        let address = Some(bus.address());
        start(address, wishes.clone(), move |notice| {
            tell.send(notice).is_ok()
        })
        .unwrap();
        (wishes, notices)
    }

    fn asked_for(asked: &Asked) -> (&str, &str) {
        (asked.what.as_str(), asked.mode.as_str())
    }

    #[test]
    fn logind_leaves_the_lid_alone_as_long_as_a_monitor_is_plugged_in() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "ignore");
        let (wishes, notices) = asks(&bus);
        assert!(logind.is_quiet());
        wishes.is(Some(Docked));
        let first = logind.asked();
        assert_eq!(asked_for(&first), ("handle-lid-switch", "block"));
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Held(Docked)));
        wishes.is(Some(Docked));
        assert!(first.is_held());
        assert!(logind.is_quiet());
        wishes.is(None);
        first.released.recv_timeout(SOON).unwrap();
        wishes.is(Some(Docked));
        assert!(logind.asked().is_held());
    }

    #[test]
    fn a_person_who_told_logind_what_a_closed_lid_does_at_the_dock_gets_that() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "lock");
        let (wishes, notices) = asks(&bus);
        wishes.is(Some(Docked));
        let left = Notice::LeftTo(Docked, "lock".to_string());
        assert_eq!(notices.recv_timeout(SOON), Ok(left));
        assert!(logind.is_quiet());
    }

    #[test]
    fn what_bachs_settings_say_about_the_lid_goes_before_what_loginds_say_about_the_dock() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "suspend");
        let (wishes, notices) = asks(&bus);
        wishes.is(Some(Docked));
        assert!(matches!(notices.recv_timeout(SOON), Ok(Notice::LeftTo(..))));
        wishes.is(Some(ByTheSettings));
        let lid = logind.asked();
        assert_eq!(asked_for(&lid), ("handle-lid-switch", "block"));
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Held(ByTheSettings)));
        assert!(lid.is_held());
        wishes.is(None);
        lid.released.recv_timeout(SOON).unwrap();
    }

    #[test]
    fn logind_leaves_the_power_button_alone_as_long_as_the_settings_name_it() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "ignore");
        let (wishes, notices) = asks(&bus);
        wishes.is(Some(PowerButton));
        let button = logind.asked();
        assert_eq!(asked_for(&button), ("handle-power-key", "block"));
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Held(PowerButton)));
        assert!(button.is_held());
        wishes.is(None);
        button.released.recv_timeout(SOON).unwrap();
    }

    #[test]
    fn the_menu_comes_by_itself_only_where_logind_would_shut_down_at_a_press() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "ignore");
        let (wishes, notices) = asks(&bus);
        wishes.is(Some(Menu));
        let button = logind.asked();
        assert_eq!(asked_for(&button), ("handle-power-key", "block"));
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Held(Menu)));
        assert!(wishes.held().granted && button.is_held());
        logind.says_of_the_button("hibernate");
        logind.comes_back();
        let left = Notice::LeftTo(Menu, "hibernate".to_string());
        assert_eq!(notices.recv_timeout(SOON), Ok(left));
        button.released.recv_timeout(SOON).unwrap();
        assert!(!wishes.held().granted && logind.is_quiet());
        wishes.is(Some(PowerButton));
        assert_eq!(asked_for(&logind.asked()).0, "handle-power-key");
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Held(PowerButton)));
    }

    #[test]
    fn a_logind_that_comes_back_and_refuses_has_the_power_button_again() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "ignore");
        let (wishes, notices) = asks(&bus);
        wishes.is(Some(PowerButton));
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Held(PowerButton)));
        assert!(wishes.held().granted);
        logind.refuses(true);
        logind.comes_back();
        assert!(matches!(
            notices.recv_timeout(SOON),
            Ok(Notice::Failed(PowerButton, _))
        ));
        assert!(!wishes.held().granted);
    }

    #[test]
    fn a_logind_that_comes_back_is_asked_again() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, "ignore");
        let (wishes, _notices) = asks(&bus);
        wishes.is(Some(Docked));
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
        let (wishes, notices) = asks(&bus);
        wishes.is(Some(Docked));
        assert!(matches!(
            notices.recv_timeout(SOON),
            Ok(Notice::Failed(Docked, why)) if why.starts_with("logind does not leave the lid to Bach")
        ));
        assert!(notices.recv_timeout(Duration::from_millis(1_500)).is_err());
        logind.refuses(false);
        assert!(logind.asked().is_held());
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Held(Docked)));
    }

    fn lid(battery: Option<LidClosed>, charger: Option<LidClosed>) -> Lid {
        let mut lid = Lid::default();
        lid.takes(&bach_config::Settings {
            lid_closed_on_battery: battery,
            lid_closed_on_charger: charger,
            ..bach_config::Settings::default()
        });
        lid
    }

    #[test]
    fn a_lid_the_settings_name_is_bachs_with_and_without_a_monitor() {
        let sleeps = Some(LidClosed::Sleep);
        for (battery, charger, is_there, docked, wish) in [
            (None, None, true, false, None),
            (None, None, true, true, Some(Docked)),
            (sleeps, None, true, false, Some(ByTheSettings)),
            (None, sleeps, true, true, Some(ByTheSettings)),
            (sleeps, sleeps, false, false, None),
        ] {
            let mut lid = lid(battery, charger);
            if is_there {
                lid.is_there();
            }
            let asks = lid.asks_logind(docked);
            assert_eq!(asks.and_then(|wishes| wishes.now()), wish);
        }
    }

    #[test]
    fn a_closed_lid_asks_for_the_sleep_that_the_settings_name() {
        let (sleep, stay) = (Some(LidClosed::Sleep), Some(LidClosed::StayAwake));
        for (battery, charger, wanted) in [
            (None, None, None),
            (sleep, None, Some(Supply::Any)),
            (None, sleep, Some(Supply::Any)),
            (sleep, stay, Some(Supply::Battery)),
            (None, stay, Some(Supply::Battery)),
            (stay, None, Some(Supply::Charger)),
            (stay, stay, None),
        ] {
            let mut lid = lid(battery, charger);
            assert_eq!(lid.wants_sleep(false, Instant::now()), None);
            assert_eq!(lid.wants_sleep(true, Instant::now()), wanted);
        }
    }

    #[test]
    fn a_lid_that_opens_calls_off_the_sleep_that_was_not_asked_for_yet() {
        let mut lid = lid(Some(LidClosed::Sleep), None);
        assert!(lid.wants_sleep(true, Instant::now()).is_some());
        let still = lid.still_wants_it();
        assert!(still());
        assert_eq!(lid.wants_sleep(false, Instant::now()), None);
        assert_eq!(lid.wants_sleep(true, Instant::now()), None);
        assert!(!still());
    }

    #[test]
    fn a_monitor_that_may_be_on_its_way_calls_off_the_sleep_too() {
        let mut lid = lid(Some(LidClosed::Sleep), None);
        assert!(lid.wants_sleep(true, Instant::now()).is_some());
        let still = lid.still_wants_it();
        lid.waits_for_a_monitor(Instant::now());
        assert!(!still());
    }

    #[test]
    fn a_setting_that_changes_calls_off_the_sleep_that_the_one_before_wanted() {
        let mut lid = lid(Some(LidClosed::Sleep), None);
        assert!(lid.wants_sleep(true, Instant::now()).is_some());
        let still = lid.still_wants_it();
        lid.takes(&bach_config::Settings::default());
        assert_eq!(lid.wants_sleep(true, Instant::now()), None);
        assert!(!still());
    }

    #[test]
    fn a_closed_lid_waits_for_a_monitor_that_is_plugged_in_right_before_or_after() {
        for (plugged_at, asks_at) in [(None, 5), (Some(4), 9)] {
            let mut lid = lid(Some(LidClosed::Sleep), None);
            let begun = Instant::now();
            lid.is(true);
            assert_eq!(lid.said(begun), Some(true));
            let asks = |second: &u64| {
                let now = begun + Duration::from_secs(*second);
                if plugged_at == Some(*second) {
                    lid.waits_for_a_monitor(now);
                }
                lid.wants_sleep(true, now).is_some()
            };
            let asked: Vec<u64> = (0..20).filter(asks).collect();
            assert_eq!(asked, [asks_at]);
        }
    }

    #[test]
    fn why_logind_refused_is_shown_and_not_recorded() {
        let refused = Notice::Failed(PowerButton, "no, says /usr/bin/x".to_string());
        assert!(refused.shown().contains("/usr/bin/x"));
        let recorded = "logind does not leave the power button to Bach";
        assert_eq!(refused.recorded(), recorded);
        assert_eq!(Notice::Held(Docked).recorded(), KEPT);
    }

    #[test]
    fn a_lid_that_stays_closed_asks_twice_a_minute_and_not_right_after_a_wake_up() {
        let mut lid = lid(Some(LidClosed::Sleep), None);
        let begun = Instant::now();
        let mut asked_at = Vec::new();
        for second in 0..100 {
            let now = begun + Duration::from_secs(second);
            if second == 40 {
                lid.rests(now);
            }
            if lid.wants_sleep(true, now).is_some() {
                asked_at.push(second);
            }
        }
        assert_eq!(asked_at, [0, 30, 70]);
    }
}

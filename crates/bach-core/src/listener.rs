mod notice;

use std::collections::BTreeMap;
use std::ffi::CStr;
use std::future::{Future, poll_fn};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::num::NonZeroUsize;
use std::os::fd::{AsFd, OwnedFd};
use std::pin::{Pin, pin};
use std::task::Poll;
use std::time::Duration;

use rustix::io::Errno;
use rustix::net::{RecvFlags, SendFlags, SocketType, recv, send, sockopt};
use rustix::process::{Resource, Rlimit, setrlimit};
use rustix::thread::set_name;
use zbus::connection::Builder;
use zbus::export::futures_core::Stream;
use zbus::fdo::Error;
use zbus::message::{Flags, Header, Type};
use zbus::{Connection, Message, MessageStream};

pub use notice::Notice;
use notice::WORD;

use crate::backend::logind::{ANSWER_WITHIN, BUS, BUS_PATH, FIRST_RETRY, LONGEST_RETRY};
use crate::control::{Holder, Why};
use crate::wayland::program;

pub const FLAG: &str = "--listener";
const CALLED: &CStr = c"bach-listener";
const MEMORY: u64 = 64 * 1024 * 1024;
const NAME: &str = "org.freedesktop.ScreenSaver";
const PATHS: [&str; 2] = ["/org/freedesktop/ScreenSaver", "/ScreenSaver"];
const RULES: [&str; 2] = [
    "type='signal',sender='org.freedesktop.DBus',path='/org/freedesktop/DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.freedesktop.ScreenSaver'",
    "type='signal',sender='org.freedesktop.DBus',path='/org/freedesktop/DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg2=''",
];
const INTROSPECTABLE: &str = "org.freedesktop.DBus.Introspectable";
const PEER: &str = "org.freedesktop.DBus.Peer";
const MAY_BE_REPLACED: u32 = 1;
const OWNER: u32 = 1;
const WAITS: u32 = 2;
const CALLS_QUEUED: NonZeroUsize = match NonZeroUsize::new(16) {
    Some(calls) => calls,
    None => NonZeroUsize::MIN,
};
pub const ASKS: usize = 512;
const ASKS_OF_ONE: usize = 64;
const TOO_MANY: &str = "too many programs ask Bach to keep the screens on";
const NOT_YOURS: &str = "this program asked nothing with that number";
const NOT_NOW: &str = "another program answers for the screens now";
const TAKES: &str = "Inhibit takes the name of the program and its reason";
const TAKES_A_NUMBER: &str = "UnInhibit takes the number that Inhibit gave";
const DESCRIBED: &str = r#"<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
  <interface name="org.freedesktop.ScreenSaver">
    <method name="Inhibit">
      <arg name="application_name" type="s" direction="in"/>
      <arg name="reason_for_inhibit" type="s" direction="in"/>
      <arg name="cookie" type="u" direction="out"/>
    </method>
    <method name="UnInhibit">
      <arg name="cookie" type="u" direction="in"/>
    </method>
  </interface>
  <interface name="org.freedesktop.DBus.Introspectable">
    <method name="Introspect">
      <arg name="xml_data" type="s" direction="out"/>
    </method>
  </interface>
  <interface name="org.freedesktop.DBus.Peer">
    <method name="Ping"/>
  </interface>
</node>
"#;

enum End {
    Lost(String),
    Unwanted,
}

#[derive(Default)]
struct Asks {
    last: u32,
    of: BTreeMap<u32, String>,
}

impl Asks {
    fn numbered_anew() -> Asks {
        let random = RandomState::new().build_hasher().finish();
        let [a, b, c, d, ..] = random.to_le_bytes();
        Asks {
            last: u32::from_le_bytes([a, b, c, d]),
            of: BTreeMap::new(),
        }
    }

    fn begins(&mut self, asker: &str) -> Result<u32, Error> {
        let theirs = self.of.values().filter(|of| *of == asker).count();
        let next = (1..=u32::MAX)
            .map(|step| self.last.wrapping_add(step))
            .find(|cookie| *cookie != 0 && !self.of.contains_key(cookie))
            .filter(|_| self.of.len() < ASKS && theirs < ASKS_OF_ONE);
        let cookie = next.ok_or_else(|| Error::LimitsExceeded(TOO_MANY.to_string()))?;
        self.last = cookie;
        self.of.insert(cookie, asker.to_string());
        Ok(cookie)
    }

    fn ends(&mut self, cookie: u32, asker: &str) -> bool {
        let theirs = self.of.get(&cookie).is_some_and(|of| of == asker);
        theirs && self.of.remove(&cookie).is_some()
    }

    fn end_with(&mut self, asker: &str) -> Vec<u32> {
        let theirs = self.of.iter().filter(|(_, of)| *of == asker);
        let theirs: Vec<u32> = theirs.map(|(cookie, _)| *cookie).collect();
        self.of.retain(|_, of| of != asker);
        theirs
    }
}

pub fn serve() -> Result<(), String> {
    let line = std::io::stdin().as_fd().try_clone_to_owned();
    let line = line.map_err(|error| format!("cannot keep the line to Bach: {error}"))?;
    if !matches!(sockopt::socket_type(&line), Ok(SocketType::SEQPACKET)) {
        return Err(format!("bach {FLAG} is started by Bach itself"));
    }
    let _ = set_name(CALLED);
    let most = Rlimit {
        current: Some(MEMORY),
        maximum: Some(MEMORY),
    };
    setrlimit(Resource::Data, most).map_err(|error| format!("cannot limit its memory: {error}"))?;
    let theirs = line.try_clone();
    ends_with(theirs.map_err(|error| format!("cannot listen to Bach: {error}"))?)?;
    listens(None, &|notice| tells(&line, &notice), std::thread::sleep);
    Ok(())
}

fn ends_with(bach: OwnedFd) -> Result<(), String> {
    let waits = move || {
        loop {
            match recv(&bach, &mut [0; 1], RecvFlags::empty()) {
                Err(Errno::INTR) => {}
                Ok((length, _)) if length > 0 => {}
                _ => std::process::exit(0),
            }
        }
    };
    let thread = std::thread::Builder::new().spawn(waits);
    (thread.map(drop)).map_err(|error| format!("cannot watch whether Bach runs: {error}"))
}

fn tells(line: &OwnedFd, notice: &Notice) -> bool {
    let text = notice.written();
    loop {
        match send(line, text.as_bytes(), SendFlags::NOSIGNAL) {
            Err(Errno::INTR) => {}
            sent => return sent.is_ok(),
        }
    }
}

fn listens(address: Option<&str>, tell: &impl Fn(Notice) -> bool, mut rest: impl FnMut(Duration)) {
    let mut asks = Asks::numbered_anew();
    let mut wait = FIRST_RETRY;
    let mut reported = false;
    loop {
        let mut found = false;
        let end = zbus::block_on(follow(address, &mut asks, tell, &mut found));
        asks.of.clear();
        match end {
            End::Unwanted => return,
            End::Lost(why) => {
                if found {
                    wait = FIRST_RETRY;
                    reported = false;
                }
                if !reported && !tell(Notice::NoBus(why)) {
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
    asks: &mut Asks,
    tell: &impl Fn(Notice) -> bool,
    found: &mut bool,
) -> End {
    let (mut host, mut messages) = match Host::opens(address, asks, tell).await {
        Ok(opened) => opened,
        Err(why) => return End::Lost(why),
    };
    *found = true;
    let mut wanted = host.says_how_it_stands().await;
    while wanted {
        let message = match next(&host.asking, &mut messages).await {
            Ok(message) => message,
            Err(why) => return End::Lost(why),
        };
        wanted = match message.message_type() {
            Type::MethodCall => host.is_called(&message).await,
            Type::Signal => host.is_told(&message).await,
            _ => true,
        };
    }
    End::Unwanted
}

async fn connect(address: Option<&str>) -> Result<Connection, String> {
    let builder = match address {
        Some(address) => Builder::address(address),
        None => Builder::session(),
    };
    builder
        .max_queued(CALLS_QUEUED)
        .method_timeout(ANSWER_WITHIN)
        .build()
        .await
        .map_err(|e| format!("cannot connect to the session bus: {e}"))
}

async fn next(asking: &Connection, messages: &mut MessageStream) -> Result<Message, String> {
    let mut closed = pin!(asking.closed());
    poll_fn(|context| {
        let closes = || Err("the session bus closed the connection".to_string());
        if let Poll::Ready(item) = Pin::new(&mut *messages).poll_next(context) {
            let message = item.map(|item| item.map_err(|e| format!("the session bus failed: {e}")));
            return Poll::Ready(message.unwrap_or_else(closes));
        }
        closed.as_mut().poll(context).map(|()| closes())
    })
    .await
}

struct Host<'a, T> {
    listening: Connection,
    asking: Connection,
    asks: &'a mut Asks,
    tell: &'a T,
    owns: bool,
}

enum Asked {
    Inhibit,
    UnInhibit,
    Introspect,
    Ping,
}

enum Answer {
    Cookie(u32),
    Described,
    Done,
}

impl<'a, T: Fn(Notice) -> bool> Host<'a, T> {
    async fn opens(
        address: Option<&str>,
        asks: &'a mut Asks,
        tell: &'a T,
    ) -> Result<(Host<'a, T>, MessageStream), String> {
        let listening = connect(address).await?;
        let asking = connect(address).await?;
        let messages = MessageStream::from(&listening);
        for rule in RULES {
            listening
                .call_method(Some(BUS), BUS_PATH, Some(BUS), "AddMatch", &rule)
                .await
                .map_err(|e| format!("the session bus does not tell which programs go: {e}"))?;
        }
        let answer = listening
            .call_method(
                Some(BUS),
                BUS_PATH,
                Some(BUS),
                "RequestName",
                &(NAME, MAY_BE_REPLACED),
            )
            .await
            .and_then(|reply| reply.body().deserialize::<u32>());
        let owns = match answer {
            Ok(OWNER) => true,
            Ok(WAITS) => false,
            Ok(answer) => return Err(format!("the session bus answered {answer} for {NAME}")),
            Err(e) => return Err(format!("the session bus does not give Bach {NAME}: {e}")),
        };
        let host = Host {
            listening,
            asking,
            asks,
            tell,
            owns,
        };
        Ok((host, messages))
    }

    async fn asks_the_bus(&self, what: &str, name: &str) -> zbus::Result<Message> {
        self.asking
            .call_method(Some(BUS), BUS_PATH, Some(BUS), what, &name)
            .await
    }

    async fn process_of(&self, name: &str) -> Result<Option<i32>, Error> {
        let told = self.asks_the_bus("GetConnectionUnixProcessID", name).await;
        match told.and_then(|reply| reply.body().deserialize::<u32>()) {
            Ok(process) => Ok(i32::try_from(process).ok()),
            Err(zbus::Error::FDO(error)) if matches!(*error, Error::NameHasNoOwner(_)) => {
                Err(*error)
            }
            Err(_) => Ok(None),
        }
    }

    async fn says_how_it_stands(&self) -> bool {
        if self.owns {
            return (self.tell)(Notice::Hears);
        }
        let told = self.asks_the_bus("GetNameOwner", NAME).await;
        let process = match told.and_then(|reply| reply.body().deserialize::<String>()) {
            Ok(owner) => self.process_of(&owner).await.unwrap_or_default(),
            Err(_) => None,
        };
        let name = process.and_then(program);
        (self.tell)(Notice::Another { name, process })
    }

    async fn is_told(&mut self, message: &Message) -> bool {
        let Some((name, owner)) = changed(message) else {
            return true;
        };
        if name == NAME {
            let ours = self.listening.unique_name().map(|name| name.as_str());
            let owns = ours == Some(owner.as_str());
            let known = owns && self.owns;
            self.owns = owns;
            if !owns {
                self.asks.of.clear();
            }
            return known || self.says_how_it_stands().await;
        }
        let ended = match owner.is_empty() {
            true => self.asks.end_with(&name),
            false => Vec::new(),
        };
        let mut ended = ended.into_iter().map(Notice::Stops);
        ended.all(self.tell)
    }

    async fn is_called(&mut self, message: &Message) -> bool {
        let header = message.header();
        let Some(asker) = header.sender().map(|name| name.to_string()) else {
            return true;
        };
        let (answer, notice) = match asked(&header) {
            Ok(Asked::Inhibit) => match self.inhibits(message, &asker).await {
                Ok((cookie, who)) => {
                    let notice = Notice::Asks(cookie, who);
                    (Ok(Answer::Cookie(cookie)), Some(notice))
                }
                Err(error) => (Err(error), None),
            },
            Ok(Asked::UnInhibit) => match self.uninhibits(message, &asker) {
                Ok(cookie) => (Ok(Answer::Done), Some(Notice::Stops(cookie))),
                Err(error) => (Err(error), None),
            },
            Ok(Asked::Introspect) => (Ok(Answer::Described), None),
            Ok(Asked::Ping) => (Ok(Answer::Done), None),
            Err(error) => (Err(error), None),
        };
        if !notice.is_none_or(self.tell) {
            return false;
        }
        self.answers(&header, answer).await;
        true
    }

    async fn inhibits(&mut self, message: &Message, asker: &str) -> Result<(u32, Holder), Error> {
        if !self.owns {
            return Err(Error::Failed(NOT_NOW.to_string()));
        }
        let body = message.body();
        let Ok((name, _)) = body.deserialize::<(&str, &str)>() else {
            return Err(Error::InvalidArgs(TAKES.to_string()));
        };
        let process = self.process_of(asker).await?;
        Ok((self.asks.begins(asker)?, holder(name, process)))
    }

    fn uninhibits(&mut self, message: &Message, asker: &str) -> Result<u32, Error> {
        let Ok(cookie) = message.body().deserialize::<u32>() else {
            return Err(Error::InvalidArgs(TAKES_A_NUMBER.to_string()));
        };
        match self.asks.ends(cookie, asker) {
            true => Ok(cookie),
            false => Err(Error::InvalidArgs(NOT_YOURS.to_string())),
        }
    }

    async fn answers(&self, header: &Header<'_>, answer: Result<Answer, Error>) {
        let flags = header.primary().flags();
        if flags.contains(Flags::NO_REPLY_EXPECTED) {
            return;
        }
        let _ = match answer {
            Ok(Answer::Cookie(cookie)) => self.listening.reply(header, &cookie).await,
            Ok(Answer::Described) => self.listening.reply(header, &DESCRIBED).await,
            Ok(Answer::Done) => self.listening.reply(header, &()).await,
            Err(error) => self.listening.reply_dbus_error(header, error).await,
        };
    }
}

fn changed(message: &Message) -> Option<(String, String)> {
    let header = message.header();
    let of_the_bus = header.sender()?.as_str() == BUS && header.interface()?.as_str() == BUS;
    if !of_the_bus || header.member()?.as_str() != "NameOwnerChanged" {
        return None;
    }
    let (name, _, owner): (String, String, String) = message.body().deserialize().ok()?;
    Some((name, owner))
}

fn asked(header: &Header<'_>) -> Result<Asked, Error> {
    let path = header.path().map_or("", |path| path.as_str());
    if !PATHS.contains(&path) {
        return Err(Error::UnknownObject(format!("Bach has nothing at {path}")));
    }
    let interface = header.interface().map(|interface| interface.as_str());
    let member = header.member().map_or("", |member| member.as_str());
    match (interface, member) {
        (None | Some(NAME), "Inhibit") => Ok(Asked::Inhibit),
        (None | Some(NAME), "UnInhibit") => Ok(Asked::UnInhibit),
        (None | Some(INTROSPECTABLE), "Introspect") => Ok(Asked::Introspect),
        (None | Some(PEER), "Ping") => Ok(Asked::Ping),
        _ => Err(Error::UnknownMethod(format!(
            "Bach does not offer {member}"
        ))),
    }
}

fn holder(name: &str, process: Option<i32>) -> Holder {
    let program = process.and_then(program);
    let name = name.trim();
    let name = match name.strip_prefix('/') {
        Some(path) => path.rsplit('/').next().unwrap_or(path),
        None => name,
    };
    let fits = !name.is_empty() && name.len() <= WORD;
    let name = fits.then(|| name.to_string());
    Holder {
        program: program.filter(|program| name.as_ref() != Some(program)),
        name,
        process,
        why: Why::Asks,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;
    use crate::backend::test_bus::{self, Bus, folder};

    const SOON: Duration = Duration::from_secs(10);
    const A_MOMENT: Duration = Duration::from_millis(300);
    const REPLACES: u32 = 2;
    const PATH: &str = "/org/freedesktop/ScreenSaver";
    const OLD_PATH: &str = "/ScreenSaver";

    fn own() -> i32 {
        std::process::id() as i32
    }

    fn hears(address: String) -> Receiver<Notice> {
        let (tell, notices) = channel();
        std::thread::spawn(move || {
            let tell = |notice| tell.send(notice).is_ok();
            listens(Some(&address), &tell, std::thread::sleep);
        });
        notices
    }

    fn heard(notices: &Receiver<Notice>) -> Notice {
        notices.recv_timeout(SOON).expect("nothing was told")
    }

    fn who(name: &str) -> Holder {
        Holder {
            name: Some(name.to_string()),
            program: program(own()),
            process: Some(own()),
            why: Why::Asks,
        }
    }

    fn another() -> Notice {
        Notice::Another {
            name: program(own()),
            process: Some(own()),
        }
    }

    struct App(Connection);

    impl App {
        fn on(bus: &Bus) -> App {
            let address = bus.address();
            App(zbus::block_on(Builder::address(address.as_str()).build()).unwrap())
        }

        fn calls<B>(&self, path: &str, interface: &str, member: &str, body: &B) -> Answered
        where
            B: zbus::export::serde::Serialize + zbus::DynamicType,
        {
            let sent = self
                .0
                .call_method(Some(NAME), path, Some(interface), member, body);
            zbus::block_on(sent).map_err(|error| match error {
                zbus::Error::MethodError(name, ..) => name.to_string(),
                zbus::Error::FDO(error) => zbus::DBusError::name(&*error).to_string(),
                error => panic!("{error}"),
            })
        }

        fn asks(&self, path: &str, name: &str) -> Result<u32, String> {
            let answer = self.calls(path, NAME, "Inhibit", &(name, "a video"))?;
            Ok(answer.body().deserialize().unwrap())
        }

        fn takes_back(&self, number: u32) -> Result<(), String> {
            self.calls(PATH, NAME, "UnInhibit", &number).map(drop)
        }

        fn takes_the_name(&self, flags: u32) -> u32 {
            let wanted = (NAME, flags);
            let sent = self
                .0
                .call_method(Some(BUS), BUS_PATH, Some(BUS), "RequestName", &wanted);
            zbus::block_on(sent).unwrap().body().deserialize().unwrap()
        }

        fn goes(self) {
            zbus::block_on(self.0.close()).unwrap();
        }
    }

    type Answered = Result<Message, String>;

    fn error(name: &str) -> String {
        format!("org.freedesktop.DBus.Error.{name}")
    }

    #[test]
    fn an_app_asks_at_either_path_and_only_it_can_take_that_back() {
        let bus = Bus::start(folder());
        let notices = hears(bus.address());
        assert_eq!(heard(&notices), Notice::Hears);
        let (player, other) = (App::on(&bus), App::on(&bus));
        let first = player.asks(PATH, "/opt/my player/player").unwrap();
        assert_eq!(heard(&notices), Notice::Asks(first, who("player")));
        let second = player.asks(OLD_PATH, "player").unwrap();
        assert_eq!(heard(&notices), Notice::Asks(second, who("player")));
        assert_ne!(first, second);
        assert_eq!(other.takes_back(first), Err(error("InvalidArgs")));
        assert_eq!(player.takes_back(first), Ok(()));
        assert_eq!(heard(&notices), Notice::Stops(first));
        assert_eq!(player.takes_back(first), Err(error("InvalidArgs")));
        assert_eq!(player.takes_back(second), Ok(()));
        assert_eq!(heard(&notices), Notice::Stops(second));
    }

    #[test]
    fn what_an_app_asked_ends_when_the_app_goes_and_not_when_somebody_says_so() {
        let bus = Bus::start(folder());
        let notices = hears(bus.address());
        assert_eq!(heard(&notices), Notice::Hears);
        let (player, other) = (App::on(&bus), App::on(&bus));
        let first = player.asks(PATH, "a").unwrap();
        let second = player.asks(PATH, "b").unwrap();
        let third = other.asks(PATH, "c").unwrap();
        for (number, name) in [(first, "a"), (second, "b"), (third, "c")] {
            assert_eq!(heard(&notices), Notice::Asks(number, who(name)));
        }
        let gone = player.0.unique_name().unwrap().to_string();
        let lie = (gone.as_str(), gone.as_str(), "");
        let sent = other
            .0
            .emit_signal(Some(NAME), BUS_PATH, BUS, "NameOwnerChanged", &lie);
        zbus::block_on(sent).unwrap();
        assert!(notices.recv_timeout(A_MOMENT).is_err());
        player.goes();
        assert_eq!(heard(&notices), Notice::Stops(first));
        assert_eq!(heard(&notices), Notice::Stops(second));
        assert!(notices.recv_timeout(A_MOMENT).is_err());
    }

    #[test]
    fn another_program_that_answers_apps_is_named_and_bach_follows_it() {
        let bus = Bus::start(folder());
        let first = App::on(&bus);
        assert_eq!(first.takes_the_name(0), OWNER);
        let notices = hears(bus.address());
        assert_eq!(heard(&notices), another());
        first.goes();
        assert_eq!(heard(&notices), Notice::Hears);
        let player = App::on(&bus);
        let number = player.asks(PATH, "player").unwrap();
        assert_eq!(heard(&notices), Notice::Asks(number, who("player")));
        let second = App::on(&bus);
        assert_eq!(second.takes_the_name(REPLACES), OWNER);
        assert_eq!(heard(&notices), another());
        second.goes();
        assert_eq!(heard(&notices), Notice::Hears);
        assert_eq!(player.takes_back(number), Err(error("InvalidArgs")));
        let again = player.asks(PATH, "player").unwrap();
        assert_ne!(again, number);
        assert_eq!(heard(&notices), Notice::Asks(again, who("player")));
    }

    #[test]
    fn a_bus_that_is_not_there_is_told_once_and_looked_for_again() {
        let place = folder();
        let address = test_bus::address(&place);
        let (tell, notices) = channel();
        let (rested, rests) = channel();
        std::thread::spawn(move || {
            listens(
                Some(&address),
                &|notice| tell.send(notice).is_ok(),
                |time| {
                    let _ = rested.send(time);
                    std::thread::sleep(Duration::from_millis(50));
                },
            );
        });
        let Notice::NoBus(why) = heard(&notices) else {
            panic!("a missing bus was not told");
        };
        assert!(why.starts_with("cannot connect to the session bus: "));
        let waits: Vec<Duration> = rests.iter().take(3).collect();
        assert_eq!(waits, [1, 2, 4].map(Duration::from_secs));
        let mut bus = Bus::start(place);
        assert_eq!(heard(&notices), Notice::Hears);
        bus.stop();
        assert!(matches!(heard(&notices), Notice::NoBus(_)));
    }

    #[test]
    fn what_bach_does_not_offer_is_refused_and_what_it_offers_is_described() {
        let bus = Bus::start(folder());
        let notices = hears(bus.address());
        assert_eq!(heard(&notices), Notice::Hears);
        let app = App::on(&bus);
        for (path, interface, member, refused) in [
            (PATH, NAME, "GetActive", "UnknownMethod"),
            (PATH, NAME, "Introspect", "UnknownMethod"),
            (PATH, NAME, "Inhibit", "InvalidArgs"),
            (PATH, NAME, "UnInhibit", "InvalidArgs"),
            ("/", NAME, "Inhibit", "UnknownObject"),
        ] {
            let answer = app.calls(path, interface, member, &"a video");
            assert_eq!(answer.map(drop), Err(error(refused)), "{member} at {path}");
        }
        assert!(app.calls(PATH, PEER, "Ping", &()).is_ok());
        for path in PATHS {
            let answer = app.calls(path, INTROSPECTABLE, "Introspect", &()).unwrap();
            let described: String = answer.body().deserialize().unwrap();
            assert!(described.contains("<method name=\"Inhibit\">"));
        }
        assert!(notices.recv_timeout(A_MOMENT).is_err());
    }

    #[test]
    fn one_app_has_64_asks_and_all_together_512_and_no_number_is_given_twice() {
        let mut asks = Asks {
            last: u32::MAX - 1,
            ..Asks::default()
        };
        let first: Vec<u32> = (0..64).map(|_| asks.begins(":1.1").unwrap()).collect();
        assert_eq!(first[..3], [u32::MAX, 1, 2]);
        assert!(matches!(asks.begins(":1.1"), Err(Error::LimitsExceeded(_))));
        for app in 2..9 {
            for _ in 0..64 {
                asks.begins(&format!(":1.{app}")).unwrap();
            }
        }
        assert!(matches!(
            asks.begins(":1.99"),
            Err(Error::LimitsExceeded(_))
        ));
        assert!(!asks.ends(first[0], ":1.2"));
        assert!(asks.ends(first[0], ":1.1"));
        asks.last = u32::MAX - 1;
        assert_eq!(asks.begins(":1.99").unwrap(), u32::MAX);
        assert_eq!(asks.end_with(":1.1"), first[1..]);
        asks.last = u32::MAX;
        assert_eq!(asks.begins(":1.1").unwrap(), 1);
        assert!(asks.end_with(":1.7000").is_empty());
    }

    #[test]
    fn an_app_is_called_what_it_says_and_its_program_only_when_that_differs() {
        let ours = program(own());
        let named = |name: &str| {
            let holder = holder(name, Some(own()));
            (holder.name, holder.program)
        };
        assert_eq!(named(""), (None, ours.clone()));
        assert_eq!(named(" "), (None, ours.clone()));
        assert_eq!(named(ours.as_deref().unwrap()), (ours.clone(), None));
        let told = |name: &str| (Some(name.to_string()), ours.clone());
        assert_eq!(named("/opt/google/chrome/chrome"), told("chrome"));
        assert_eq!(named("Player / Video"), told("Player / Video"));
        assert_eq!(named("org.example.video"), told("org.example.video"));
        let long = "x".repeat(WORD);
        assert_eq!(named(&long), told(&long));
        assert_eq!(named(&format!("{long}x")), (None, ours.clone()));
        let unknown = holder("", None);
        assert_eq!((unknown.name, unknown.program), (None, None));
    }
}

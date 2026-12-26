use std::collections::{BTreeMap, HashMap};
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use zbus::export::futures_core::Stream;
use zbus::message::Type;
use zbus::names::MemberName;

use zbus::{Connection, MatchRule, Message, MessageStream, OwnedObjectPath, OwnedVariant};

use super::logind::{
    self, ASKING_CLOSED, FIRST_RETRY, LOGIND, LOGIND_PATH, LONGEST_RETRY, MANAGER, PROPERTIES,
    SIGNALS_QUEUED,
};
use crate::control::Login;

const SESSION: &str = "org.freedesktop.login1.Session";
const LOOKED_AT: usize = 16;
const NO_SUCH_SESSION: &str = "org.freedesktop.login1.NoSuchSession";

type Listed = (String, u32, String, String, OwnedObjectPath);

#[derive(Debug, PartialEq, Eq)]
pub enum Notice {
    Lock,
    Unlock,
    Open { round: u64, open: Vec<Login> },
    Failed(Option<String>),
    Mute(String),
}

#[derive(Default)]
struct Wanted {
    locked: Option<bool>,
    locks_others: Option<u64>,
    asked: BTreeMap<String, bool>,
    looks: Option<u64>,
    looked: Option<u64>,
    failed: BTreeMap<Kind, Failed>,
    waker: Option<Waker>,
}

struct Failed {
    why: String,
    rests: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Hint,
    LockOthers,
    Look,
}

impl Wanted {
    fn tries(&mut self, kind: Kind) {
        if let Some(failed) = self.failed.get_mut(&kind) {
            failed.rests = false;
        }
    }

    fn wants(&self, ask: Ask) -> bool {
        match ask {
            Ask::Hint(locked) => self.locked == Some(locked),
            Ask::LockOthers(round) => self.locks_others == Some(round),
            Ask::Look(round) => self.looks == Some(round),
        }
    }

    fn rests(&self, kind: Kind) -> bool {
        self.failed.get(&kind).is_some_and(|failed| failed.rests)
    }

    fn first(&self, told: Option<bool>) -> Option<Ask> {
        let hint = self.locked.filter(|locked| told != Some(*locked));
        [
            hint.map(Ask::Hint),
            self.locks_others.map(Ask::LockOthers),
            self.looks.map(Ask::Look),
        ]
        .into_iter()
        .flatten()
        .find(|ask| !self.rests(ask.kind()))
    }
}

#[derive(Clone, Default)]
pub struct Logins(Arc<Mutex<Wanted>>);

impl Logins {
    pub fn locked(&self, locked: bool) {
        self.wants(|wanted| {
            if wanted.locked.replace(locked) != Some(locked) {
                wanted.tries(Kind::Hint);
            }
            if !locked {
                wanted.locks_others = None;
                wanted.looks = None;
                wanted.looked = None;
            }
        });
    }

    pub fn lock_the_others(&self, round: u64) {
        self.wants(|wanted| {
            if wanted.locked.replace(true) != Some(true) {
                wanted.tries(Kind::Hint);
            }
            wanted.locks_others = Some(round);
            wanted.asked.clear();
            wanted.tries(Kind::LockOthers);
        });
    }

    pub fn look(&self, round: u64) {
        self.wants(|wanted| {
            wanted.looks = Some(round);
            wanted.tries(Kind::Look);
        });
    }

    pub fn tries_again(&self) {
        self.wants(|wanted| {
            for failed in wanted.failed.values_mut() {
                failed.rests = false;
            }
        });
    }

    fn begins_with_a_new_logind(&self) {
        self.tries_again();
        self.wants(|wanted| wanted.looks = wanted.looks.or(wanted.looked));
    }

    fn wants(&self, change: impl FnOnce(&mut Wanted)) {
        let waker = {
            let mut wanted = self.held();
            change(&mut wanted);
            wanted.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    fn held(&self) -> MutexGuard<'_, Wanted> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next(&self, told: Option<bool>, waker: &Waker) -> Option<Ask> {
        let mut wanted = self.held();
        let ask = wanted.first(told);
        wanted.waker = ask.is_none().then(|| waker.clone());
        ask
    }

    fn still_wants(&self, ask: Ask) -> bool {
        self.held().wants(ask)
    }

    fn turn(&self, ask: Ask, session: &str) -> Option<Turn> {
        let wanted = self.held();
        match (ask, wanted.asked.get(session)) {
            (Ask::LockOthers(_), Some(true)) => None,
            (Ask::LockOthers(_), None) => (wanted.asked.len() < LOOKED_AT).then_some(Turn::New),
            _ => Some(Turn::First),
        }
    }

    fn begins_to_ask(&self, ask: Ask, session: &str) -> bool {
        let mut wanted = self.held();
        if !wanted.wants(ask) {
            return false;
        }
        if let Some(answered) = wanted.asked.get(session) {
            return !answered;
        }
        let room = wanted.asked.len() < LOOKED_AT;
        if room {
            wanted.asked.insert(session.to_string(), false);
        }
        room
    }

    fn was_answered(&self, ask: Ask, session: &str) {
        let mut wanted = self.held();
        if wanted.wants(ask)
            && let Some(answered) = wanted.asked.get_mut(session)
        {
            *answered = true;
        }
    }

    fn carried_out(&self, ask: Ask) {
        let mut wanted = self.held();
        if !wanted.wants(ask) {
            return;
        }
        wanted.failed.remove(&ask.kind());
        match ask {
            Ask::Hint(_) => {}
            Ask::LockOthers(_) => wanted.locks_others = None,
            Ask::Look(_) => wanted.looked = wanted.looks.take(),
        }
    }

    fn failed(&self, ask: Ask, why: String) -> Option<Notice> {
        let mut wanted = self.held();
        if !wanted.wants(ask) {
            return None;
        }
        let failed = Failed {
            why: why.clone(),
            rests: true,
        };
        let before = wanted.failed.insert(ask.kind(), failed);
        let new = before.is_none_or(|before| before.why != why);
        Some(Notice::Failed(new.then_some(why)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    Hint(bool),
    LockOthers(u64),
    Look(u64),
}

impl Ask {
    fn kind(self) -> Kind {
        match self {
            Ask::Hint(_) => Kind::Hint,
            Ask::LockOthers(_) => Kind::LockOthers,
            Ask::Look(_) => Kind::Look,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Turn {
    First,
    New,
}

enum End {
    Lost(String),
    Unwanted,
}

pub fn start<T>(address: Option<String>, logins: Logins, tell: T) -> Result<(), String>
where
    T: Fn(Notice) -> bool + Send + 'static,
{
    std::thread::Builder::new()
        .name("bach-logins".to_string())
        .spawn(move || serve(address.as_deref(), &logins, &tell, std::thread::sleep))
        .map(drop)
        .map_err(|e| format!("cannot start the thread that talks to logind about logins: {e}"))
}

fn serve(
    address: Option<&str>,
    logins: &Logins,
    tell: &impl Fn(Notice) -> bool,
    mut rest: impl FnMut(Duration),
) {
    let mut wait = FIRST_RETRY;
    let mut reported = false;
    loop {
        let mut found = false;
        match zbus::block_on(follow(address, logins, tell, &mut found)) {
            End::Unwanted => return,
            End::Lost(why) => {
                if found {
                    wait = FIRST_RETRY;
                    reported = false;
                }
                if !reported && !tell(Notice::Mute(why)) {
                    return;
                }
                reported = true;
            }
        }
        rest(wait);
        wait = wait.saturating_mul(2).min(LONGEST_RETRY);
    }
}

struct Place {
    logind: String,
    path: OwnedObjectPath,
    hint: Option<bool>,
}

struct Signals {
    owners: MessageStream,
    words: MessageStream,
    owner: Option<Message>,
    word: Option<Message>,
}

impl Signals {
    fn next(&mut self, context: &mut Context<'_>) -> Poll<Heard> {
        let lost = filled(&mut self.owner, &mut self.owners, context)
            .and_then(|()| filled(&mut self.word, &mut self.words, context))
            .and_then(|()| filled(&mut self.owner, &mut self.owners, context));
        if let Err(why) = lost {
            return Poll::Ready(Heard::End(why));
        }
        let at = |message: &Option<Message>| message.as_ref().map(Message::recv_position);
        let owner_first = match (at(&self.owner), at(&self.word)) {
            (Some(owner), Some(word)) => owner < word,
            (owner, _) => owner.is_some(),
        };
        let first = if owner_first {
            self.owner.take().map(Heard::Owner)
        } else {
            self.word.take().map(Heard::Word)
        };
        first.map_or(Poll::Pending, Poll::Ready)
    }
}

fn filled(
    slot: &mut Option<Message>,
    signals: &mut MessageStream,
    context: &mut Context<'_>,
) -> Result<(), String> {
    if slot.is_none()
        && let Poll::Ready(item) = Pin::new(signals).poll_next(context)
    {
        *slot = Some(logind::arrived(item)?);
    }
    Ok(())
}

enum Heard {
    Owner(Message),
    Word(Message),
    Ask(Ask),
    End(String),
}

async fn follow(
    address: Option<&str>,
    logins: &Logins,
    tell: &impl Fn(Notice) -> bool,
    found: &mut bool,
) -> End {
    let (asking, mut signals) = match opened(address).await {
        Ok(opened) => opened,
        Err(why) => return End::Lost(why),
    };
    let mut owner = match logind::owner(&asking).await {
        Ok(owner) => owner,
        Err(why) => return End::Lost(why),
    };
    let mut place = None;
    loop {
        if place.is_none()
            && let Some(logind) = owner.as_deref()
        {
            match placed(&asking, logind).await {
                Ok(new) => place = Some(new),
                Err(why) => return End::Lost(why),
            }
            logins.begins_with_a_new_logind();
            *found = true;
        }
        let hint = place.as_ref().map(|place: &Place| place.hint);
        let told = match next(&asking, &mut signals, hint, logins).await {
            Heard::End(why) => return End::Lost(why),
            Heard::Owner(message) => {
                if let Some(next) = logind::changed(&message, owner.as_deref()) {
                    owner = next;
                    place = None;
                }
                true
            }
            Heard::Word(message) => match place.as_ref().and_then(|place| word(&message, place)) {
                Some(notice) => tell(notice),
                None => true,
            },
            Heard::Ask(ask) => {
                let Some(place) = place.as_mut() else {
                    continue;
                };
                match done(&asking, place, logins, ask).await {
                    Ok(notice) => {
                        logins.carried_out(ask);
                        notice.is_none_or(tell)
                    }
                    Err(why) => logins.failed(ask, why).is_none_or(tell),
                }
            }
        };
        if !told {
            return End::Unwanted;
        }
    }
}

async fn opened(address: Option<&str>) -> Result<(Connection, Signals), String> {
    let listening = logind::connect(address).await?;
    let asking = logind::connect(address).await?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(LOGIND)
        .interface(SESSION)
        .build()
        .map_err(|e| format!("cannot describe logind's word to lock: {e}"))?;
    let signals = Signals {
        owners: logind::owners(&listening).await?,
        words: MessageStream::for_match_rule(rule, &listening, Some(SIGNALS_QUEUED))
            .await
            .map_err(|e| format!("cannot ask the system bus for logind's word to lock: {e}"))?,
        owner: None,
        word: None,
    };
    Ok((asking, signals))
}

async fn next(
    asking: &Connection,
    signals: &mut Signals,
    hint: Option<Option<bool>>,
    logins: &Logins,
) -> Heard {
    let mut closed = pin!(asking.closed());
    poll_fn(|context| {
        if let Poll::Ready(heard) = signals.next(context) {
            return Poll::Ready(heard);
        }
        if let Some(ask) = hint.and_then(|told| logins.next(told, context.waker())) {
            return Poll::Ready(Heard::Ask(ask));
        }
        if closed.as_mut().poll(context).is_ready() {
            return Poll::Ready(Heard::End(ASKING_CLOSED.to_string()));
        }
        Poll::Pending
    })
    .await
}

fn word(message: &Message, place: &Place) -> Option<Notice> {
    let header = message.header();
    let ours = logind::from_logind(header.sender()?.as_str(), &place.logind)
        && header.path()?.as_str() == place.path.as_str();
    match header.member().map(MemberName::as_str) {
        Some("Lock") if ours => Some(Notice::Lock),
        Some("Unlock") if ours => Some(Notice::Unlock),
        _ => None,
    }
}

async fn placed(asking: &Connection, logind: &str) -> Result<Place, String> {
    Ok(Place {
        logind: logind.to_string(),
        path: session(asking, logind).await?,
        hint: None,
    })
}

async fn session(asking: &Connection, logind: &str) -> Result<OwnedObjectPath, String> {
    asking
        .call_method(
            Some(logind),
            LOGIND_PATH,
            Some(MANAGER),
            "GetSessionByPID",
            &(std::process::id(),),
        )
        .await
        .and_then(|reply| reply.body().deserialize::<OwnedObjectPath>())
        .map_err(|e| format!("logind did not say which login Bach belongs to: {e}"))
}

async fn done(
    asking: &Connection,
    place: &mut Place,
    logins: &Logins,
    ask: Ask,
) -> Result<Option<Notice>, String> {
    match ask {
        Ask::Hint(locked) => {
            place.hint = None;
            asking
                .call_method(
                    Some(place.logind.as_str()),
                    &place.path,
                    Some(SESSION),
                    "SetLockedHint",
                    &(locked,),
                )
                .await
                .map_err(|e| {
                    format!("logind did not take the word whether the session is locked: {e}")
                })?;
            place.hint = Some(locked);
            Ok(None)
        }
        Ask::LockOthers(_) => {
            let mut missed = None;
            for Login { session, .. } in open(asking, place, logins, ask).await? {
                if !logins.begins_to_ask(ask, &session) {
                    continue;
                }
                let asked = asking
                    .call_method(
                        Some(place.logind.as_str()),
                        LOGIND_PATH,
                        Some(MANAGER),
                        "LockSession",
                        &(session.as_str(),),
                    )
                    .await;
                match asked {
                    Err(error) if !is_an_answer(&error) => missed = Some(error),
                    _ => logins.was_answered(ask, &session),
                }
            }
            missed.map_or(Ok(None), |e| {
                Err(format!(
                    "logind did not answer when asked to lock another login: {e}"
                ))
            })
        }
        Ask::Look(round) => {
            let open = open(asking, place, logins, ask).await?;
            Ok(logins
                .still_wants(ask)
                .then_some(Notice::Open { round, open }))
        }
    }
}

async fn open(
    asking: &Connection,
    place: &Place,
    logins: &Logins,
    ask: Ask,
) -> Result<Vec<Login>, String> {
    let listed: Vec<Listed> = asking
        .call_method(
            Some(place.logind.as_str()),
            LOGIND_PATH,
            Some(MANAGER),
            "ListSessions",
            &(),
        )
        .await
        .and_then(|reply| reply.body().deserialize())
        .map_err(|e| format!("logind did not list the logins: {e}"))?;
    let ours = rustix::process::getuid().as_raw();
    let mut others: Vec<_> = listed
        .into_iter()
        .filter(|(_, user, _, seat, path)| *user == ours && !seat.is_empty() && *path != place.path)
        .filter_map(|(session, _, _, _, path)| Some((logins.turn(ask, &session)?, session, path)))
        .collect();
    others.sort_by_key(|(turn, ..)| *turn);
    let mut open = Vec::new();
    for (_, session, path) in others.into_iter().take(LOOKED_AT) {
        if !logins.still_wants(ask) {
            break;
        }
        let told = asking
            .call_method(
                Some(place.logind.as_str()),
                &path,
                Some(PROPERTIES),
                "GetAll",
                &(SESSION,),
            )
            .await
            .and_then(|reply| reply.body().deserialize::<HashMap<String, OwnedVariant>>());
        let console = match told {
            Ok(told) if is_open(&told) => number(&told, "VTNr"),
            Err(error) if !is_gone(&error) => None,
            _ => continue,
        };
        open.push(Login { session, console });
    }
    Ok(open)
}

fn is_an_answer(error: &zbus::Error) -> bool {
    use zbus::fdo::Error;
    match error {
        zbus::Error::FDO(error) => !matches!(
            **error,
            Error::NoReply(_)
                | Error::ServiceUnknown(_)
                | Error::NameHasNoOwner(_)
                | Error::NoServer(_)
                | Error::Disconnected(_)
                | Error::Timeout(_)
                | Error::TimedOut(_)
        ),
        zbus::Error::MethodError(..) => true,
        _ => false,
    }
}

fn is_gone(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::FDO(error) => matches!(**error, zbus::fdo::Error::UnknownObject(_)),
        zbus::Error::MethodError(name, _, _) => name.as_str() == NO_SUCH_SESSION,
        _ => false,
    }
}

fn is_open(told: &HashMap<String, OwnedVariant>) -> bool {
    let of_a_person = text(told, "Class").is_some_and(|class| class.starts_with("user"));
    let ends = text(told, "State") == Some("closing");
    let locked = told
        .get("LockedHint")
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false);
    of_a_person && !ends && !locked
}

fn text<'a>(told: &'a HashMap<String, OwnedVariant>, name: &str) -> Option<&'a str> {
    told.get(name)
        .and_then(|value| <&str>::try_from(value).ok())
}

fn number(told: &HashMap<String, OwnedVariant>, name: &str) -> Option<u32> {
    told.get(name)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|number| *number > 0)
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;
    use std::sync::mpsc::{Receiver, Sender, channel};

    use zbus::connection::Builder;
    use zbus::{ObjectPath, Variant};

    use super::*;
    use crate::backend::test_bus::{Bus, folder};

    const SOON: Duration = Duration::from_secs(10);
    const A_MOMENT: Duration = Duration::from_millis(300);
    const OURS: &str = "/org/freedesktop/login1/session/_31";
    const DENIED: &str = "org.freedesktop.DBus.Error.AccessDenied";
    const NO_REPLY: &str = "org.freedesktop.DBus.Error.NoReply";

    #[derive(Clone)]
    struct Session {
        id: &'static str,
        user: u32,
        seat: &'static str,
        console: u32,
        class: &'static str,
        state: &'static str,
        locked: bool,
        read: Read,
    }

    #[derive(Clone)]
    enum Read {
        Answered,
        Refused(&'static str),
        Held(Arc<Barrier>),
    }

    fn session(id: &'static str, console: u32) -> Session {
        Session {
            id,
            user: rustix::process::getuid().as_raw(),
            seat: "seat0",
            console,
            class: "user",
            state: "online",
            locked: false,
            read: Read::Answered,
        }
    }

    fn path(id: &str) -> String {
        format!("/org/freedesktop/login1/session/_3{id}")
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Asked {
        Hint(String, bool),
        Lock(String),
        List,
        Read,
    }

    struct FakeLogind {
        connection: Connection,
        asked: Receiver<Asked>,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Knows {
        Bach,
        Another,
    }

    #[derive(Clone)]
    enum Fault {
        None,
        SlowHint(Arc<Barrier>),
        NoHint,
        NoWordOnTheOpening,
        NoList,
        NoWordAbout(&'static str),
    }

    impl FakeLogind {
        fn start(bus: &Bus, sessions: Vec<Session>) -> FakeLogind {
            FakeLogind::with(bus, Knows::Bach, Fault::None, sessions)
        }

        fn with(bus: &Bus, knows: Knows, fault: Fault, sessions: Vec<Session>) -> FakeLogind {
            let (connection, calls) = zbus::block_on(async {
                let connection = Builder::address(bus.address().as_str())
                    .build()
                    .await
                    .unwrap();
                let calls = MessageStream::from(&connection);
                connection.request_name(LOGIND).await.unwrap();
                (connection, calls)
            });
            let (tell, asked) = channel();
            let serving = connection.clone();
            std::thread::spawn(move || {
                zbus::block_on(serves(serving, calls, tell, (knows, fault), &sessions));
            });
            FakeLogind { connection, asked }
        }

        fn says(&self, path: &str, word: &str) {
            says(&self.connection, None, path, word);
        }

        fn asked(&self) -> Asked {
            self.asked
                .recv_timeout(SOON)
                .expect("Bach asked logind nothing")
        }

        fn asked_nothing_more(&self) -> bool {
            self.asked.recv_timeout(A_MOMENT).is_err()
        }

        fn vanish(self) {
            zbus::block_on(self.connection.close()).unwrap();
        }
    }

    fn says(connection: &Connection, to: Option<&str>, path: &str, word: &str) {
        zbus::block_on(connection.emit_signal(to, path, SESSION, word, &())).unwrap();
    }

    async fn serves(
        connection: Connection,
        mut calls: MessageStream,
        tell: Sender<Asked>,
        (knows, fault): (Knows, Fault),
        sessions: &[Session],
    ) {
        while let Some(Ok(call)) = poll_fn(|context| Pin::new(&mut calls).poll_next(context)).await
        {
            if call.message_type() != Type::MethodCall {
                continue;
            }
            let header = call.header();
            let member = header.member().unwrap().as_str();
            let at = header.path().unwrap().as_str();
            let ours = ObjectPath::try_from(OURS).unwrap();
            let sent = match member {
                "GetSession" if knows == Knows::Another => {
                    let another = ObjectPath::try_from(path("7")).unwrap();
                    connection.reply(&header, &another).await
                }
                "GetSessionByPID" if knows == Knows::Bach => {
                    let process: u32 = call.body().deserialize().unwrap();
                    assert_eq!(process, std::process::id());
                    connection.reply(&header, &ours).await
                }
                "SetLockedHint" => {
                    let locked = call.body().deserialize().unwrap();
                    let _ = tell.send(Asked::Hint(at.to_string(), locked));
                    if let Fault::SlowHint(barrier) = &fault {
                        barrier.wait();
                    }
                    match fault {
                        Fault::NoHint => connection.reply_error(&header, DENIED, &"no").await,
                        Fault::NoWordOnTheOpening if !locked => {
                            connection.reply_error(&header, NO_REPLY, &"no").await
                        }
                        _ => connection.reply(&header, &()).await,
                    }
                }
                "ListSessions" if matches!(fault, Fault::NoList) => {
                    let _ = tell.send(Asked::List);
                    continue;
                }
                "ListSessions" => {
                    let list: Vec<_> = sessions
                        .iter()
                        .map(|session| {
                            let path = ObjectPath::try_from(path(session.id)).unwrap();
                            (session.id, session.user, "someone", session.seat, path)
                        })
                        .collect();
                    connection.reply(&header, &list).await
                }
                "GetAll" => {
                    let session = sessions.iter().find(|session| path(session.id) == at);
                    let session = session.unwrap();
                    if let Read::Held(barrier) = &session.read {
                        let _ = tell.send(Asked::Read);
                        barrier.wait();
                    }
                    if let Read::Refused(error) = session.read {
                        connection.reply_error(&header, error, &"no").await.unwrap();
                        continue;
                    }
                    let told: HashMap<&str, Variant<'_>> = HashMap::from([
                        ("Class", session.class.into()),
                        ("State", session.state.into()),
                        ("VTNr", session.console.into()),
                        ("LockedHint", session.locked.into()),
                    ]);
                    connection.reply(&header, &told).await
                }
                "LockSession" => {
                    let session: String = call.body().deserialize().unwrap();
                    let silent = matches!(fault, Fault::NoWordAbout(id) if id == session);
                    let _ = tell.send(Asked::Lock(session));
                    let error = if silent { NO_REPLY } else { DENIED };
                    connection.reply_error(&header, error, &"no").await
                }
                _ => connection.reply_error(&header, DENIED, &"no").await,
            };
            if sent.is_err() {
                return;
            }
        }
    }

    fn listener(address: String) -> (Logins, Receiver<Notice>) {
        let (tell, notices) = channel();
        let logins = Logins::default();
        start(Some(address), logins.clone(), move |notice| {
            tell.send(notice).is_ok()
        })
        .unwrap();
        (logins, notices)
    }

    fn hint(locked: bool) -> Asked {
        Asked::Hint(OURS.to_string(), locked)
    }

    fn login(session: &str, console: Option<u32>) -> Login {
        Login {
            session: session.to_string(),
            console,
        }
    }

    #[test]
    fn logind_is_told_whether_the_session_is_locked_and_again_when_it_is_a_new_one() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, vec![session("1", 1)]);
        let (logins, _notices) = listener(bus.address());
        logins.locked(false);
        assert_eq!(logind.asked(), hint(false));
        logins.locked(false);
        assert!(logind.asked_nothing_more());
        logins.locked(true);
        assert_eq!(logind.asked(), hint(true));
        logind.vanish();
        let logind = FakeLogind::start(&bus, vec![session("1", 1)]);
        assert_eq!(logind.asked(), hint(true));
    }

    #[test]
    fn a_desktop_that_is_not_the_one_bach_runs_in_is_never_taken_for_it() {
        let bus = Bus::start(folder());
        let sessions = vec![session("1", 1), session("7", 3)];
        let logind = FakeLogind::with(&bus, Knows::Another, Fault::None, sessions);
        let (logins, notices) = listener(bus.address());
        logins.lock_the_others(1);
        let told = notices.recv_timeout(SOON);
        assert!(matches!(told, Ok(Notice::Mute(_))), "{told:?}");
        assert!(logind.asked_nothing_more());
    }

    #[test]
    fn a_refused_word_is_reported_once_and_keeps_bach_from_nothing_else() {
        let bus = Bus::start(folder());
        let sessions = vec![session("1", 1), session("7", 3)];
        let logind = FakeLogind::with(&bus, Knows::Bach, Fault::NoHint, sessions);
        let (logins, notices) = listener(bus.address());
        logins.lock_the_others(1);
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(logind.asked(), Asked::Lock("7".to_string()));
        let Ok(Notice::Failed(Some(why))) = notices.recv_timeout(SOON) else {
            panic!("a refused word went unnoticed");
        };
        assert!(why.starts_with("logind did not take the word whether"));
        assert!(logind.asked_nothing_more());
        logind.says(OURS, "Lock");
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Lock));
        logins.tries_again();
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Failed(None)));
        logins.locked(false);
        assert_eq!(logind.asked(), hint(false));
    }

    #[test]
    fn a_logind_that_goes_before_it_lists_the_logins_leaves_the_ask_to_the_next_one() {
        let bus = Bus::start(folder());
        let sessions = vec![session("1", 1), session("7", 3)];
        let logind = FakeLogind::with(&bus, Knows::Bach, Fault::NoList, sessions.clone());
        let (logins, _notices) = listener(bus.address());
        logins.lock_the_others(1);
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(logind.asked(), Asked::List);
        logind.vanish();
        let logind = FakeLogind::start(&bus, sessions);
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(logind.asked(), Asked::Lock("7".to_string()));
        assert!(logind.asked_nothing_more());
    }

    #[test]
    fn a_logind_that_goes_while_it_tells_about_a_login_leaves_that_one_to_the_next() {
        let bus = Bus::start(folder());
        let answers = Arc::new(Barrier::new(2));
        let mut slow = session("7", 3);
        slow.read = Read::Held(answers.clone());
        let logind = FakeLogind::start(&bus, vec![session("1", 1), slow]);
        let (logins, notices) = listener(bus.address());
        logins.lock_the_others(1);
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(logind.asked(), Asked::Read);
        logind.vanish();
        answers.wait();
        let failed = notices.recv_timeout(SOON);
        let Ok(Notice::Failed(Some(why))) = failed else {
            panic!("an unheard request to lock went unnoticed: {failed:?}");
        };
        assert!(why.starts_with("logind did not answer when asked to lock another login"));
        let logind = FakeLogind::start(&bus, vec![session("1", 1), session("7", 3)]);
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(logind.asked(), Asked::Lock("7".to_string()));
        logins.tries_again();
        assert!(logind.asked_nothing_more(), "it was asked twice");
    }

    #[test]
    fn a_new_lock_is_told_also_when_nobody_answered_to_the_opening_before_it() {
        let bus = Bus::start(folder());
        let sessions = vec![session("1", 1)];
        let logind = FakeLogind::with(&bus, Knows::Bach, Fault::NoWordOnTheOpening, sessions);
        let (logins, notices) = listener(bus.address());
        logins.locked(true);
        assert_eq!(logind.asked(), hint(true));
        logins.locked(false);
        assert_eq!(logind.asked(), hint(false));
        let told = notices.recv_timeout(SOON);
        assert!(matches!(told, Ok(Notice::Failed(Some(_)))), "{told:?}");
        logins.locked(true);
        assert_eq!(logind.asked(), hint(true));
        assert!(logind.asked_nothing_more());
    }

    #[test]
    fn nobody_is_asked_to_lock_any_more_once_the_session_is_open_again() {
        let bus = Bus::start(folder());
        let answers = Arc::new(Barrier::new(2));
        let mut slow = session("7", 3);
        slow.read = Read::Held(answers.clone());
        let sessions = vec![session("1", 1), slow, session("8", 4)];
        let logind = FakeLogind::start(&bus, sessions);
        let (logins, notices) = listener(bus.address());
        logins.lock_the_others(1);
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(logind.asked(), Asked::Read);
        logins.locked(false);
        answers.wait();
        assert_eq!(logind.asked(), hint(false));
        assert!(logind.asked_nothing_more());
        logins.look(1);
        assert_eq!(logind.asked(), Asked::Read);
        logins.locked(false);
        answers.wait();
        assert!(notices.recv_timeout(A_MOMENT).is_err());
    }

    #[test]
    fn a_login_that_cannot_be_read_counts_as_open_and_one_that_is_gone_does_not() {
        let refused = |id, error| {
            let mut session = session(id, 3);
            session.read = Read::Refused(error);
            session
        };
        let sessions = vec![
            session("1", 1),
            refused("7", NO_REPLY),
            refused("8", "org.freedesktop.DBus.Error.UnknownObject"),
            refused("9", NO_SUCH_SESSION),
        ];
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, sessions);
        let (logins, notices) = listener(bus.address());
        logins.lock_the_others(4);
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(logind.asked(), Asked::Lock("7".to_string()));
        logins.look(4);
        let open = vec![login("7", None)];
        assert_eq!(
            notices.recv_timeout(SOON),
            Ok(Notice::Open { round: 4, open })
        );
        assert!(logind.asked_nothing_more());
    }

    #[test]
    fn only_logind_can_ask_and_only_for_the_session_bach_is_in() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, vec![session("1", 1)]);
        let (logins, notices) = listener(bus.address());
        logins.locked(false);
        assert_eq!(logind.asked(), hint(false));
        let stranger = zbus::block_on(async {
            Builder::address(bus.address().as_str())
                .build()
                .await
                .unwrap()
        });
        let everybody: Vec<String> = zbus::block_on(async {
            stranger
                .call_method(
                    Some("org.freedesktop.DBus"),
                    "/org/freedesktop/DBus",
                    Some("org.freedesktop.DBus"),
                    "ListNames",
                    &(),
                )
                .await
                .unwrap()
                .body()
                .deserialize()
                .unwrap()
        });
        for name in everybody.iter().filter(|name| name.starts_with(':')) {
            says(&stranger, Some(name), OURS, "Lock");
        }
        says(&stranger, None, OURS, "Lock");
        logind.says(&path("7"), "Lock");
        logind.says(OURS, "PauseDevice");
        assert!(notices.recv_timeout(A_MOMENT).is_err());
        logind.says(OURS, "Lock");
        logind.says(OURS, "Unlock");
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Lock));
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Unlock));
    }

    #[test]
    fn a_word_to_lock_counts_when_logind_goes_right_after_it() {
        let bus = Bus::start(folder());
        let answers = Arc::new(Barrier::new(2));
        let slow = Fault::SlowHint(answers.clone());
        let logind = FakeLogind::with(&bus, Knows::Bach, slow, vec![session("1", 1)]);
        let (logins, notices) = listener(bus.address());
        logins.locked(false);
        assert_eq!(logind.asked(), hint(false));
        logind.says(OURS, "Lock");
        zbus::block_on(logind.connection.release_name(LOGIND)).unwrap();
        std::thread::sleep(A_MOMENT);
        answers.wait();
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Lock));
        logind.says(OURS, "Lock");
        assert!(notices.recv_timeout(A_MOMENT).is_err());
    }

    #[test]
    fn a_word_to_lock_counts_when_logind_has_only_just_come() {
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, vec![session("1", 1)]);
        let (logins, notices) = listener(bus.address());
        logins.locked(false);
        assert_eq!(logind.asked(), hint(false));
        logind.says(OURS, "Unlock");
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Unlock));
        logind.vanish();
        let logind = FakeLogind::start(&bus, vec![session("1", 1)]);
        logind.says(OURS, "Lock");
        assert_eq!(notices.recv_timeout(SOON), Ok(Notice::Lock));
        assert!(notices.recv_timeout(A_MOMENT).is_err());
    }

    #[test]
    fn the_other_open_logins_of_the_person_are_asked_to_lock_and_named() {
        let mut stranger = session("2", 2);
        stranger.user += 1;
        let mut from_afar = session("3", 0);
        from_afar.seat = "";
        let mut ending = session("4", 4);
        ending.state = "closing";
        let mut greeter = session("5", 5);
        greeter.class = "greeter";
        let mut locked = session("6", 6);
        locked.locked = true;
        let mut early = session("8", 0);
        early.class = "user-early";
        let sessions = vec![
            session("1", 1),
            stranger,
            from_afar,
            ending,
            greeter,
            locked,
            session("7", 3),
            early,
        ];
        let bus = Bus::start(folder());
        let logind = FakeLogind::start(&bus, sessions);
        let (logins, notices) = listener(bus.address());
        logins.lock_the_others(1);
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(logind.asked(), Asked::Lock("7".to_string()));
        assert_eq!(logind.asked(), Asked::Lock("8".to_string()));
        assert!(notices.recv_timeout(A_MOMENT).is_err());
        logins.look(1);
        let open = vec![login("7", Some(3)), login("8", None)];
        assert_eq!(
            notices.recv_timeout(SOON),
            Ok(Notice::Open { round: 1, open })
        );
        assert!(logind.asked_nothing_more());
    }

    #[test]
    fn at_most_sixteen_other_logins_are_looked_at() {
        let mut sessions = vec![session("1", 1)];
        sessions.extend(std::iter::repeat_n(session("7", 3), 40));
        let bus = Bus::start(folder());
        let _logind = FakeLogind::start(&bus, sessions);
        let (logins, notices) = listener(bus.address());
        logins.look(1);
        let Ok(Notice::Open { open, .. }) = notices.recv_timeout(SOON) else {
            panic!("nobody was looked at");
        };
        assert_eq!(open.len(), LOOKED_AT);
    }

    #[test]
    fn a_logind_that_does_not_know_bach_is_reported_once() {
        let bus = Bus::start(folder());
        let _logind = FakeLogind::with(&bus, Knows::Another, Fault::None, Vec::new());
        let (tell, notices) = channel();
        let (rested, rests) = channel();
        let address = bus.address();
        std::thread::spawn(move || {
            serve(
                Some(&address),
                &Logins::default(),
                &|notice| tell.send(notice).is_ok(),
                |wait| {
                    let _ = rested.send(wait);
                    std::thread::sleep(Duration::from_millis(1));
                },
            );
        });
        let Ok(Notice::Mute(why)) = notices.recv_timeout(SOON) else {
            panic!("a logind that knows nothing went unnoticed");
        };
        assert!(why.starts_with("logind did not say which login Bach belongs to"));
        let waits: Vec<u64> = (0..8)
            .map(|_| rests.recv_timeout(SOON).unwrap().as_secs())
            .collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60]);
        assert!(notices.try_recv().is_err());
    }

    #[test]
    fn without_logind_nothing_is_said_and_one_that_comes_is_told() {
        let bus = Bus::start(folder());
        let (logins, notices) = listener(bus.address());
        logins.locked(true);
        logins.lock_the_others(1);
        assert!(notices.recv_timeout(A_MOMENT).is_err());
        let logind = FakeLogind::start(&bus, vec![session("1", 1), session("7", 3)]);
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(logind.asked(), Asked::Lock("7".to_string()));
    }

    #[test]
    fn an_ask_that_was_not_carried_out_before_the_opening_is_forgotten() {
        let logins = Logins::default();
        logins.locked(true);
        logins.lock_the_others(1);
        logins.look(1);
        logins.locked(false);
        let waker = Waker::noop();
        assert_eq!(logins.next(None, waker), Some(Ask::Hint(false)));
        assert_eq!(logins.next(Some(false), waker), None);
        logins.lock_the_others(2);
        logins.look(2);
        assert_eq!(logins.next(Some(false), waker), Some(Ask::Hint(true)));
        assert_eq!(logins.next(Some(true), waker), Some(Ask::LockOthers(2)));
        logins.carried_out(Ask::LockOthers(1));
        assert_eq!(logins.next(Some(true), waker), Some(Ask::LockOthers(2)));
        logins.carried_out(Ask::LockOthers(2));
        assert_eq!(logins.next(Some(true), waker), Some(Ask::Look(2)));
        logins.carried_out(Ask::Look(2));
        assert_eq!(logins.next(Some(true), waker), None);
    }

    #[test]
    fn what_failed_rests_until_it_is_tried_again_and_the_others_go_on() {
        let logins = Logins::default();
        let waker = Waker::noop();
        let why = || "no".to_string();
        logins.lock_the_others(1);
        logins.look(1);
        let said = Some(Notice::Failed(Some(why())));
        assert_eq!(logins.failed(Ask::Hint(true), why()), said);
        assert_eq!(logins.next(None, waker), Some(Ask::LockOthers(1)));
        assert_eq!(logins.failed(Ask::LockOthers(1), why()), said);
        assert_eq!(logins.next(None, waker), Some(Ask::Look(1)));
        logins.carried_out(Ask::Look(1));
        assert_eq!(logins.next(None, waker), None);
        logins.tries_again();
        assert_eq!(logins.next(None, waker), Some(Ask::Hint(true)));
        assert_eq!(
            logins.failed(Ask::Hint(true), why()),
            Some(Notice::Failed(None))
        );
        logins.locked(true);
        assert_eq!(logins.next(None, waker), Some(Ask::LockOthers(1)));
        logins.locked(false);
        assert_eq!(logins.next(None, waker), Some(Ask::Hint(false)));
        logins.carried_out(Ask::Hint(false));
        assert_eq!(logins.next(Some(false), waker), None);
        logins.lock_the_others(2);
        logins.look(2);
        for late in [Ask::Hint(false), Ask::LockOthers(1), Ask::Look(1)] {
            assert_eq!(logins.failed(late, why()), None);
        }
        assert_eq!(logins.next(None, waker), Some(Ask::Hint(true)));
        assert_eq!(logins.next(Some(true), waker), Some(Ask::LockOthers(2)));
        logins.carried_out(Ask::LockOthers(2));
        assert_eq!(logins.next(Some(true), waker), Some(Ask::Look(2)));
    }

    #[test]
    fn at_most_sixteen_logins_are_asked_under_one_lock_however_often_it_is_tried() {
        let logins = Logins::default();
        let ask = Ask::LockOthers(1);
        logins.lock_the_others(1);
        for number in 0..100 {
            let new = number.to_string();
            assert!(logins.begins_to_ask(ask, "silent"));
            assert_eq!(logins.begins_to_ask(ask, &new), number < 15, "{number}");
            logins.was_answered(ask, &new);
            assert!(!logins.begins_to_ask(ask, &new));
        }
        assert_eq!(logins.held().asked.len(), LOOKED_AT);
        logins.was_answered(ask, "silent");
        assert!(!logins.begins_to_ask(ask, "silent"));
        logins.lock_the_others(2);
        assert!(!logins.begins_to_ask(ask, "3"));
        assert!(logins.begins_to_ask(Ask::LockOthers(2), "3"));
    }

    #[test]
    fn a_login_that_got_no_answer_is_asked_again_also_when_new_ones_are_listed_before_it() {
        const OTHERS: [&str; LOOKED_AT] = [
            "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p",
        ];
        const LATER: [&str; LOOKED_AT] = [
            "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P",
        ];
        let others = || OTHERS.map(|id| session(id, 3));
        let bus = Bus::start(folder());
        let mut sessions = vec![session("1", 1)];
        sessions.extend(others());
        let logind = FakeLogind::with(&bus, Knows::Bach, Fault::NoWordAbout("p"), sessions);
        let (logins, notices) = listener(bus.address());
        logins.lock_the_others(1);
        assert_eq!(logind.asked(), hint(true));
        for id in OTHERS {
            assert_eq!(logind.asked(), Asked::Lock(id.to_string()));
        }
        let told = notices.recv_timeout(SOON);
        assert!(matches!(told, Ok(Notice::Failed(Some(_)))), "{told:?}");
        logind.vanish();
        let mut sessions = vec![session("1", 1)];
        sessions.extend(LATER.map(|id| session(id, 4)));
        sessions.extend(others());
        let logind = FakeLogind::start(&bus, sessions);
        assert_eq!(logind.asked(), hint(true));
        assert_eq!(logind.asked(), Asked::Lock("p".to_string()));
        assert!(logind.asked_nothing_more());
        logins.look(1);
        let Ok(Notice::Open { open, .. }) = notices.recv_timeout(SOON) else {
            panic!("nobody was looked at");
        };
        assert_eq!(open.first(), Some(&login("A", Some(4))));
        assert_eq!(open.len(), LOOKED_AT);
    }

    #[test]
    fn a_new_login_is_not_even_read_once_a_lock_asked_as_many_as_it_may() {
        let logins = Logins::default();
        let ask = Ask::LockOthers(1);
        logins.lock_the_others(1);
        for number in 0..LOOKED_AT {
            assert_eq!(logins.turn(ask, "new"), Some(Turn::New), "{number}");
            assert!(logins.begins_to_ask(ask, &number.to_string()));
        }
        assert_eq!(logins.turn(ask, "new"), None);
        assert_eq!(logins.turn(ask, "3"), Some(Turn::First));
        logins.was_answered(ask, "3");
        assert_eq!(logins.turn(ask, "3"), None);
        for session in ["new", "3"] {
            assert_eq!(logins.turn(Ask::Look(1), session), Some(Turn::First));
        }
    }

    #[test]
    fn a_new_logind_is_looked_at_anew_while_the_session_is_locked() {
        let logins = Logins::default();
        let waker = Waker::noop();
        logins.locked(true);
        logins.look(1);
        logins.carried_out(Ask::Look(1));
        assert_eq!(logins.next(Some(true), waker), None);
        logins.begins_with_a_new_logind();
        assert_eq!(logins.next(Some(true), waker), Some(Ask::Look(1)));
        logins.carried_out(Ask::Look(1));
        logins.locked(false);
        logins.begins_with_a_new_logind();
        assert_eq!(logins.next(Some(false), waker), None);
    }
}

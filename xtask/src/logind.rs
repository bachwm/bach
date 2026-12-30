use std::cell::RefCell;
use std::collections::HashMap;
use std::future::poll_fn;
use std::io::{BufRead, BufReader, Read};
use std::os::fd::OwnedFd;
use std::path::Path;
use std::pin::Pin;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use zbus::connection::Builder;
use zbus::export::futures_core::Stream;
use zbus::message::Type;
use zbus::{Connection, Message, MessageStream};
use zbus::{ObjectPath, Variant};

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
const OURS: &str = "/org/freedesktop/login1/session/_31";
const OTHER: &str = "/org/freedesktop/login1/session/_37";
pub const OTHER_SESSION: &str = "7";
pub const OTHER_CONSOLE: u32 = 5;
pub const THE_LID: (&str, &str) = ("the lid", "handle-lid-switch");
pub const THE_BUTTON: (&str, &str) = ("the power button", "handle-power-key");
const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
const START_WITHIN: Duration = Duration::from_secs(10);
const A_GLANCE: Duration = Duration::from_millis(300);

pub fn config(address: &str) -> String {
    format!(
        "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n<busconfig>\n  <listen>{address}</listen>\n  <auth>EXTERNAL</auth>\n  <policy context=\"default\">\n    <allow send_destination=\"*\" eavesdrop=\"true\"/>\n    <allow eavesdrop=\"true\"/>\n    <allow own=\"*\"/>\n  </policy>\n</busconfig>\n"
    )
}

pub struct Bus {
    daemon: Child,
}

impl Bus {
    pub fn start(daemon: &Path, config: &Path) -> Result<Bus, String> {
        let mut command = Command::new(daemon);
        command
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--nopidfile", "--print-address"]);
        Bus::started(command, START_WITHIN)
    }

    fn started(mut command: Command, within: Duration) -> Result<Bus, String> {
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                format!(
                    "cannot start {}: {e}",
                    Path::new(command.get_program()).display()
                )
            })?;
        let (tell, told) = channel();
        if let Some(printed) = child.stdout.take() {
            let reading = std::thread::Builder::new()
                .name("stand-in-bus".to_string())
                .spawn(move || {
                    let mut ready = String::new();
                    let _ = BufReader::new(printed).read_line(&mut ready);
                    let _ = tell.send(ready);
                });
            if let Err(e) = reading {
                let _ = child.kill().and_then(|()| child.wait());
                return Err(format!(
                    "cannot wait for the bus of the stand-in logind: {e}"
                ));
            }
        }
        match told.recv_timeout(within) {
            Ok(ready) if ready.starts_with("unix:") => Ok(Bus { daemon: child }),
            Ok(_) | Err(RecvTimeoutError::Disconnected) => {
                let _ = child.kill();
                let said = child
                    .wait_with_output()
                    .map(|output| String::from_utf8_lossy(&output.stderr).trim().to_string())
                    .unwrap_or_default();
                Err(format!(
                    "the bus for the stand-in logind did not start: {said}"
                ))
            }
            Err(RecvTimeoutError::Timeout) => {
                let _ = child.kill().and_then(|()| child.wait());
                Err(format!(
                    "the bus for the stand-in logind did not say its address within {} seconds",
                    within.as_secs()
                ))
            }
        }
    }

    pub fn stop(self) {
        drop(self);
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lock {
    Held,
    LetGo(Instant),
    Lost(String),
}

pub struct Asked {
    pub what: String,
    pub mode: String,
    pub notices: usize,
    let_go: Receiver<Result<Instant, String>>,
    ended: RefCell<Option<Lock>>,
}

impl Asked {
    pub fn lock(&self, within: Duration) -> Lock {
        if let Some(ended) = self.ended.borrow().as_ref() {
            return ended.clone();
        }
        let lock = match self.let_go.recv_timeout(within) {
            Ok(Ok(at)) => Lock::LetGo(at),
            Ok(Err(problem)) => Lock::Lost(problem),
            Err(RecvTimeoutError::Timeout) => return Lock::Held,
            Err(RecvTimeoutError::Disconnected) => {
                Lock::Lost("nobody watches the lock any more".to_string())
            }
        };
        self.ended.replace(Some(lock.clone()));
        lock
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    Hint(bool),
    LockSession(String),
    Suspend,
}

pub struct StandIn {
    connection: Connection,
    asked: Receiver<Asked>,
    told: Receiver<Told>,
    notices: Arc<AtomicUsize>,
}

impl StandIn {
    pub fn start(address: &str) -> Result<StandIn, String> {
        let (connection, calls) = zbus::block_on(async {
            let connection = Builder::address(address)
                .method_timeout(ANSWER_WITHIN)
                .build()
                .await
                .map_err(|e| format!("the stand-in logind cannot reach its bus: {e}"))?;
            let calls = MessageStream::from(&connection);
            connection
                .request_name(LOGIND)
                .await
                .map_err(|e| format!("the stand-in logind cannot take logind's name: {e}"))?;
            Ok::<_, String>((connection, calls))
        })?;
        let (tell, asked) = channel();
        let (tells, told) = channel();
        let serving = connection.clone();
        let notices = Arc::new(AtomicUsize::new(0));
        let counted = notices.clone();
        std::thread::Builder::new()
            .name("stand-in-logind".to_string())
            .spawn(move || zbus::block_on(serve(serving, calls, tell, tells, counted)))
            .map_err(|e| format!("cannot start the stand-in logind: {e}"))?;
        Ok(StandIn {
            connection,
            asked,
            told,
            notices,
        })
    }

    pub fn asked(&self, within: Duration) -> Option<Asked> {
        self.asked.recv_timeout(within).ok()
    }

    pub fn heard(&self, count: usize, within: Duration) -> Vec<Told> {
        let until = Instant::now() + within;
        let mut told = Vec::new();
        while told.len() < count {
            let left = until.saturating_duration_since(Instant::now());
            match self.told.recv_timeout(left) {
                Ok(word) => told.push(word),
                Err(_) => break,
            }
        }
        told.extend(self.told.try_iter());
        told
    }

    pub fn told(&self, wanted: &[Told], within: Duration, when: &str) -> Result<(), String> {
        let told = self.heard(wanted.len(), within);
        if told == wanted {
            return Ok(());
        }
        Err(format!(
            "{when}: bach told logind {told:?} and not {wanted:?}"
        ))
    }

    pub fn says(&self, word: &str) -> Result<(), String> {
        zbus::block_on(
            self.connection
                .emit_signal(None::<&str>, OURS, SESSION, word, &()),
        )
        .map_err(|e| format!("the stand-in logind cannot say {word}: {e}"))
    }

    pub fn announce(&self, sleeping: bool) -> Result<Instant, String> {
        self.notices.fetch_add(1, Ordering::SeqCst);
        let announced = Instant::now();
        zbus::block_on(async {
            self.connection
                .emit_signal(
                    None::<&str>,
                    LOGIND_PATH,
                    MANAGER,
                    "PrepareForSleep",
                    &sleeping,
                )
                .await?;
            self.connection
                .call_method(Some(BUS), BUS_PATH, Some(BUS), "GetId", &())
                .await
                .map(|_| announced)
        })
        .map_err(|e| format!("the stand-in logind cannot announce anything: {e}"))
    }
}

pub fn leaves(
    logind: &StandIn,
    (whose, what): (&str, &str),
    patience: Duration,
    steady: Duration,
    when: &str,
) -> Result<Asked, String> {
    let asked = logind
        .asked(patience)
        .ok_or_else(|| format!("{when}: bach did not ask logind to leave {whose} to it"))?;
    if asked.what != what || asked.mode != "block" {
        return Err(format!(
            "{when}: bach asked logind for {:?} in the way {:?}, not to leave {whose} to it",
            asked.what, asked.mode
        ));
    }
    held(&asked, steady, when)?;
    Ok(asked)
}

pub fn waiting_at_start(
    logind: &StandIn,
    patience: Duration,
    steady: Duration,
) -> Result<Asked, String> {
    let lock = delay(logind, patience, 0, "at its start")?;
    held(&lock, steady, "before any sleep was announced")?;
    no_more(logind, "before any sleep was announced")?;
    Ok(lock)
}

pub fn lets_sleep(logind: &StandIn, lock: &Asked, within: Duration) -> Result<(), String> {
    lets_go(logind.announce(true)?, lock, within)
}

pub fn lets_go(announced: Instant, lock: &Asked, within: Duration) -> Result<(), String> {
    match lock.lock(within) {
        Lock::LetGo(at) if at < announced => {
            Err("bach let go of its lock before the sleep was announced".to_string())
        }
        Lock::LetGo(at) => match late(announced, at, within) {
            None => Ok(()),
            Some(by) => Err(format!(
                "bach let the sleep go ahead {:.1} seconds after logind stops waiting",
                by.as_secs_f32()
            )),
        },
        Lock::Held => Err(format!(
            "bach still made logind wait {} seconds after the sleep notice",
            within.as_secs()
        )),
        Lock::Lost(problem) => Err(format!(
            "the stand-in logind cannot tell when bach let the sleep go ahead: {problem}"
        )),
    }
}

pub fn late(announced: Instant, let_go: Instant, within: Duration) -> Option<Duration> {
    let_go
        .checked_duration_since(announced + within)
        .filter(|by| !by.is_zero())
}

pub fn no_more(logind: &StandIn, when: &str) -> Result<(), String> {
    match logind.asked(A_GLANCE) {
        None => Ok(()),
        Some(extra) => Err(format!(
            "bach asked logind for another lock ({:?}, {:?}) {when}",
            extra.what, extra.mode
        )),
    }
}

pub fn waiting_after_wake(
    logind: &StandIn,
    patience: Duration,
    steady: Duration,
) -> Result<Asked, String> {
    let notices = logind.notices.load(Ordering::SeqCst);
    let again = delay(logind, patience, notices, "after the wake-up")?;
    held(&again, steady, "with no sleep announced")?;
    Ok(again)
}

fn delay(
    logind: &StandIn,
    patience: Duration,
    notices: usize,
    when: &str,
) -> Result<Asked, String> {
    let asked = logind
        .asked(patience)
        .ok_or_else(|| format!("bach did not ask logind to wait for it {when}"))?;
    if asked.what != "sleep" || asked.mode != "delay" {
        return Err(format!(
            "bach asked logind for {:?} in the way {:?} {when}, not to delay a sleep",
            asked.what, asked.mode
        ));
    }
    if asked.notices != notices {
        return Err(format!(
            "bach asked logind to wait for it after {} of the stand-in's notices, not {when}",
            asked.notices
        ));
    }
    Ok(asked)
}

fn held(lock: &Asked, steady: Duration, when: &str) -> Result<(), String> {
    match lock.lock(steady) {
        Lock::Held => Ok(()),
        Lock::LetGo(_) => Err(format!("bach let go of its lock {when}")),
        Lock::Lost(problem) => Err(format!(
            "the stand-in logind cannot tell whether bach holds its lock {when}: {problem}"
        )),
    }
}

async fn serve(
    connection: Connection,
    mut calls: MessageStream,
    tell: Sender<Asked>,
    tells: Sender<Told>,
    notices: Arc<AtomicUsize>,
) {
    while let Some(Ok(call)) = poll_fn(|context| Pin::new(&mut calls).poll_next(context)).await {
        let header = call.header();
        if call.message_type() != Type::MethodCall {
            continue;
        }
        if header.member().map(|member| member.as_str()) != Some("Inhibit") {
            if about_logins(&connection, &call, &tells).await.is_err() {
                return;
            }
            continue;
        }
        let after = notices.load(Ordering::SeqCst);
        let here = header.path().map(|path| path.as_str()) == Some(LOGIND_PATH)
            && header
                .interface()
                .is_none_or(|interface| interface.as_str() == MANAGER);
        if !here {
            let refused = connection
                .reply_error(
                    &header,
                    "org.freedesktop.DBus.Error.UnknownMethod",
                    &"logind has no Inhibit there",
                )
                .await;
            if refused.is_err() {
                return;
            }
            continue;
        }
        let asked: zbus::Result<(String, String, String, String)> = call.body().deserialize();
        let pipe = std::io::pipe();
        let (Ok((what, _who, _why, mode)), Ok((mut reader, writer))) = (asked, pipe) else {
            let refused = connection
                .reply_error(
                    &header,
                    "org.freedesktop.DBus.Error.InvalidArgs",
                    &"the stand-in logind cannot answer this",
                )
                .await;
            if refused.is_err() {
                return;
            }
            continue;
        };
        let (gone, let_go) = channel();
        let watching = std::thread::Builder::new()
            .name("stand-in-lock".to_string())
            .spawn(move || {
                let mut rest = Vec::new();
                let seen = reader
                    .read_to_end(&mut rest)
                    .map(|_| Instant::now())
                    .map_err(|e| format!("cannot read the lock's pipe: {e}"));
                let _ = gone.send(seen);
            });
        let told = tell.send(Asked {
            what,
            mode,
            notices: after,
            let_go,
            ended: RefCell::new(None),
        });
        let lock = zbus::OwnedFd::from(OwnedFd::from(writer));
        let answered = connection.reply(&header, &lock).await;
        drop(lock);
        if watching.is_err() || told.is_err() || answered.is_err() {
            return;
        }
    }
}

async fn about_logins(
    connection: &Connection,
    call: &Message,
    tells: &Sender<Told>,
) -> zbus::Result<()> {
    let header = call.header();
    let at = header.path().map(|path| path.as_str()).unwrap_or_default();
    let member = header.member().map(|member| member.as_str());
    let user = rustix::process::getuid().as_raw();
    match (at, member.unwrap_or_default()) {
        (LOGIND_PATH, "Get") => {
            let ignored = Variant::from("ignore");
            connection.reply(&header, &ignored).await
        }
        (LOGIND_PATH, "GetSessionByPID") => {
            let ours = ObjectPath::try_from(OURS)?;
            connection.reply(&header, &ours).await
        }
        (LOGIND_PATH, "ListSessions") => {
            let list = [("1", OURS), (OTHER_SESSION, OTHER)]
                .into_iter()
                .map(|(id, path)| Ok((id, user, "someone", "seat0", ObjectPath::try_from(path)?)))
                .collect::<zbus::Result<Vec<_>>>()?;
            connection.reply(&header, &list).await
        }
        (LOGIND_PATH, "Suspend") => {
            let _ = tells.send(Told::Suspend);
            connection.reply(&header, &()).await
        }
        (LOGIND_PATH, "LockSession") => {
            let _ = tells.send(Told::LockSession(call.body().deserialize()?));
            connection.reply(&header, &()).await
        }
        (OURS, "SetLockedHint") => {
            let _ = tells.send(Told::Hint(call.body().deserialize()?));
            connection.reply(&header, &()).await
        }
        (OTHER, "GetAll") => {
            let told: HashMap<&str, Variant<'_>> = HashMap::from([
                ("Class", "user".into()),
                ("State", "online".into()),
                ("VTNr", OTHER_CONSOLE.into()),
                ("LockedHint", false.into()),
            ]);
            connection.reply(&header, &told).await
        }
        (at, member) => {
            let why = format!("the stand-in logind knows no {member} at {at}");
            connection
                .reply_error(&header, "org.freedesktop.DBus.Error.UnknownMethod", &why)
                .await
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("bach-stand-in-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn bus(folder: &Path) -> (Bus, String) {
        let address = format!("unix:path={}", folder.join("bus").display());
        let file = folder.join("bus.conf");
        std::fs::write(&file, config(&address)).unwrap();
        let bus =
            Bus::start(Path::new("dbus-daemon"), &file).expect("these tests need dbus-daemon");
        (bus, address)
    }

    #[test]
    fn a_bus_that_does_not_start_says_why() {
        let folder = folder("broken");
        let file = folder.join("bus.conf");
        std::fs::write(&file, "this is no bus configuration").unwrap();
        let Err(why) = Bus::start(Path::new("dbus-daemon"), &file) else {
            panic!("a broken configuration started a bus");
        };
        assert!(why.starts_with("the bus for the stand-in logind did not start: "));
        assert!(why.len() > "the bus for the stand-in logind did not start: ".len());
        assert!(
            Bus::start(&folder.join("no-such-program"), &file)
                .is_err_and(|why| why.starts_with("cannot start "))
        );
        assert!(StandIn::start(&format!("unix:path={}", folder.join("nobody").display())).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_bus_that_starts_but_never_says_its_address_is_given_up() {
        let mut stalled = Command::new("sleep");
        stalled.arg("30");
        let started = Instant::now();
        let given_up = Bus::started(stalled, Duration::from_secs(1));
        assert_eq!(
            given_up.err(),
            Some(
                "the bus for the stand-in logind did not say its address within 1 seconds"
                    .to_string()
            )
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_bus_that_is_dropped_is_stopped_and_gone() {
        let folder = folder("dropped");
        let (bus, _address) = bus(&folder);
        let running = PathBuf::from(format!("/proc/{}", bus.daemon.id()));
        assert!(running.exists());
        drop(bus);
        assert!(!running.exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_time_logind_waits_counts_from_the_notice() {
        let announced = Instant::now();
        let within = Duration::from_secs(5);
        assert_eq!(late(announced, announced, within), None);
        assert_eq!(late(announced, announced + within, within), None);
        assert_eq!(
            late(announced, announced + Duration::from_secs(6), within),
            Some(Duration::from_secs(1))
        );
    }
}

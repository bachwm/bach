use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use zbus::Connection;
use zbus::connection::Builder;

use super::{Bus, POLL, installed, write};

const ADDRESS: &str = "unix:path=/run/bach-vm-runtime/bus";
const SOCKET: &str = "/run/bach-vm-runtime/bus";
const CONFIG: &str = "/run/bach-vm-session-bus.conf";
const NAME: &str = "org.freedesktop.ScreenSaver";
const PATH: &str = "/org/freedesktop/ScreenSaver";
const ANSWER_WITHIN: Duration = Duration::from_secs(2);
const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const REPLACES_AND_WAITS_FOR_NOTHING: u32 = 2 | 4;
const OWNER: u32 = 1;

pub struct SessionBus(Bus);

impl SessionBus {
    pub fn start() -> Result<SessionBus, String> {
        let _ = std::fs::remove_file(SOCKET);
        write(Path::new(CONFIG), &crate::logind::config(ADDRESS))?;
        Bus::start(&installed("dbus-daemon")?, Path::new(CONFIG)).map(SessionBus)
    }

    pub fn stop(self) {
        self.0.stop();
        let _ = std::fs::remove_file(SOCKET);
    }
}

fn connected() -> Result<Connection, String> {
    let bus = Builder::address(ADDRESS).method_timeout(ANSWER_WITHIN);
    zbus::block_on(bus.build())
        .map_err(|error| format!("cannot connect to the session bus: {error}"))
}

pub struct Asker(Connection);

impl Asker {
    pub fn hears_instead_of_bach() -> Result<Asker, String> {
        let bus = connected()?;
        let wanted = (NAME, REPLACES_AND_WAITS_FOR_NOTHING);
        let asked = bus.call_method(Some(BUS), BUS_PATH, Some(BUS), "RequestName", &wanted);
        let answer = zbus::block_on(asked);
        match answer.and_then(|answer| answer.body().deserialize::<u32>()) {
            Ok(OWNER) => Ok(Asker(bus)),
            Ok(other) => Err(format!("the session bus answered {other} for {NAME}")),
            Err(error) => Err(format!("the session bus does not give {NAME}: {error}")),
        }
    }

    pub fn asks(name: &str, within: Duration) -> Result<Asker, String> {
        let started = Instant::now();
        let bus = connected()?;
        let body = (name, "a film");
        loop {
            let asked = bus.call_method(Some(NAME), PATH, Some(NAME), "Inhibit", &body);
            let answer = zbus::block_on(asked);
            match answer.and_then(|answer| answer.body().deserialize::<u32>()) {
                Ok(_) => return Ok(Asker(bus)),
                Err(error) if started.elapsed() > within => {
                    return Err(format!(
                        "nobody took it when `{name}` asked over D-Bus to keep the screens on: {error}"
                    ));
                }
                Err(_) => sleep(POLL),
            }
        }
    }

    pub fn goes(self) -> Result<(), String> {
        zbus::block_on(self.0.close())
            .map_err(|error| format!("cannot leave the session bus: {error}"))
    }
}

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use bach_model::{
    Connected, ConnectorId, ConnectorReport, CrtcId, Key, Kind, Link, Mode, MonitorId,
    MonitorReport, PlaceId, Point, Scale, ScanId, Setting, Shows, Size, Snapshot, Time, Turn,
    guess,
};

pub mod driver;
mod repeats;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CardId(pub u32);

impl CardId {
    pub fn socket(self, connector: ConnectorId) -> Socket {
        Socket {
            card: self,
            connector,
        }
    }
}

impl std::fmt::Display for CardId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "card {}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Socket {
    pub card: CardId,
    pub connector: ConnectorId,
}

pub const EDID_KEPT: usize = 128;
pub const PATH_KEPT: usize = 128;
pub const PLACES_TOLD: usize = 32;
const NAMES_KEPT: usize = 64;
pub const LINK_STATUS: &str = "link-status";
pub const LINK_GOOD: u64 = 0;
pub const LINK_BAD: u64 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unlit {
    Refused(String),
    Failed(String),
}

impl Unlit {
    pub fn why(self) -> String {
        match self {
            Self::Refused(why) | Self::Failed(why) => why,
        }
    }
}

impl From<String> for Unlit {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

impl From<&str> for Unlit {
    fn from(why: &str) -> Self {
        Self::Failed(why.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order<M> {
    Reset,
    Light {
        connector: ConnectorId,
        crtc: CrtcId,
        mode: M,
    },
    Off {
        crtc: CrtcId,
    },
    Test {
        new: (ConnectorId, CrtcId, M),
        lowered: (ConnectorId, CrtcId, M),
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub kind: u32,
    pub number: u32,
    pub edid: Option<Vec<u8>>,
    pub path: Option<String>,
    pub millimetres: Option<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port<M> {
    pub id: u32,
    pub crtcs: Vec<u32>,
    pub modes: Option<Vec<M>>,
    pub facts: Facts,
    pub broken_link: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture<M> {
    pub card: String,
    pub crtcs: Vec<u32>,
    pub ports: Vec<Port<M>>,
}

pub fn monitors<M>(picture: &Picture<M>) -> Vec<(ConnectorId, Connected)> {
    picture
        .ports
        .iter()
        .filter(|port| port.modes.is_some())
        .map(|port| {
            let monitor = Connected {
                key: port.facts.edid.as_deref().and_then(Key::read),
                port: socket(picture, port),
            };
            (ConnectorId(port.id), monitor)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wish {
    pub name: String,
    pub scale: Option<Scale>,
    pub turn: Option<Turn>,
    pub mirror: Option<String>,
    pub mode: Option<bach_model::Wanted>,
    pub position: Option<Point>,
    pub off: Option<bool>,
    pub flipped: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copied {
    pub place: PlaceId,
    pub picture: Size,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Called {
    pub name: String,
    pub port: String,
    pub millimetres: Option<Size>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub scale: Scale,
    pub turn: Turn,
    pub flipped: bool,
    pub guessed: bool,
    pub shows: Shows,
}

pub fn called<M>(picture: &Picture<M>) -> Vec<(ConnectorId, Called)> {
    picture
        .ports
        .iter()
        .filter(|port| port.modes.is_some())
        .map(|port| {
            let called = Called {
                name: bach_model::name(port.facts.edid.as_deref(), &socket(picture, port)),
                port: bach_model::connector(port.facts.kind, port.facts.number),
                millimetres: port
                    .facts
                    .millimetres
                    .map(|(width, height)| Size { width, height }),
            };
            (ConnectorId(port.id), called)
        })
        .collect()
}

fn wished<'a>(wishes: &'a [Wish], called: &Called) -> Option<&'a Wish> {
    wishes.iter().find(|wish| wish.name == called.name)
}

fn named<'a>(wishes: &'a [Wish], name: &str) -> Option<&'a Wish> {
    wishes.iter().find(|wish| wish.name == name)
}

pub fn mirror_wished<'a>(wishes: &'a [Wish], name: &str) -> Option<&'a str> {
    named(wishes, name).and_then(|wish| wish.mirror.as_deref())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub called: Vec<String>,
    pub monitors: Vec<Vec<String>>,
    pub wishes: Vec<Wish>,
    pub main: Vec<String>,
    pub saved: bool,
}

impl Profile {
    pub fn saved(saved: &Saved) -> Profile {
        let called: Vec<String> = saved.wishes.iter().map(|wish| wish.name.clone()).collect();
        Profile {
            name: saved.name.clone(),
            monitors: called.iter().map(|name| vec![name.clone()]).collect(),
            called,
            wishes: saved.wishes.clone(),
            main: saved.main.clone(),
            saved: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub name: String,
    pub main: Vec<String>,
    pub wishes: Vec<Wish>,
}

pub fn wishing(name: &str) -> Wish {
    Wish {
        name: name.to_string(),
        scale: None,
        turn: None,
        mirror: None,
        mode: None,
        position: None,
        off: None,
        flipped: None,
    }
}

fn hides(wish: &Wish, kind: Kind) -> bool {
    let on_the_desktop = wish.position.is_some() || wish.scale.is_some();
    match kind {
        Kind::Mirror => wish.mirror.is_some() || on_the_desktop,
        Kind::Position | Kind::Scale if wish.mirror.is_some() => true,
        _ => wish_settings(wish)
            .iter()
            .any(|setting| setting.kind() == kind),
    }
}

pub fn under_profile(beneath: &[Wish], profile: &[Wish]) -> Vec<Wish> {
    let mut wishes = beneath.to_vec();
    for wish in profile {
        if let Some(under) = wishes.iter_mut().find(|under| under.name == wish.name) {
            if hides(wish, Kind::Mirror) {
                under.mirror = None;
            }
            if hides(wish, Kind::Position) {
                under.position = None;
            }
            if hides(wish, Kind::Scale) {
                under.scale = None;
            }
        }
        let settings = wish_settings(wish);
        let named = settings.iter().map(|setting| (wish.name.as_str(), setting));
        wishes = laid_over(&wishes, named);
    }
    wishes
}

pub fn in_place_of(beneath: &[Wish], whole: &[Wish]) -> Vec<Wish> {
    beneath
        .iter()
        .filter(|wish| named(whole, &wish.name).is_none())
        .chain(whole)
        .cloned()
        .collect()
}

pub fn hidden(profile: &[Wish], name: &str, kind: Kind) -> bool {
    named(profile, name).is_some_and(|wish| hides(wish, kind))
}

pub fn laid_over<'a>(
    file: &[Wish],
    settings: impl IntoIterator<Item = (&'a str, &'a Setting)>,
) -> Vec<Wish> {
    let mut wishes = file.to_vec();
    for (name, setting) in settings {
        if *setting == Setting::Main {
            continue;
        }
        let at = match wishes.iter().position(|wish| wish.name == name) {
            Some(at) => at,
            None => {
                wishes.push(wishing(name));
                wishes.len() - 1
            }
        };
        let Some(wish) = wishes.get_mut(at) else {
            continue;
        };
        match setting {
            Setting::Mode(wanted) => wish.mode = Some(*wanted),
            Setting::Scale(scale) => wish.scale = Some(*scale),
            Setting::Turn(turn) => wish.turn = Some(*turn),
            Setting::Position(at) => wish.position = Some(*at),
            Setting::Off(off) => wish.off = Some(*off),
            Setting::Mirror(copied) => wish.mirror.clone_from(copied),
            Setting::Flip(flipped) => wish.flipped = Some(*flipped),
            Setting::Main => {}
        }
    }
    wishes
}

pub fn file_gives(file: &[Wish], name: &str, kind: Kind) -> bool {
    named(file, name).is_some_and(|wish| match kind {
        Kind::Mode => wish.mode.is_some(),
        Kind::Scale => wish.scale.is_some(),
        Kind::Turn => wish.turn.is_some(),
        Kind::Position => wish.position.is_some(),
        Kind::Screen => wish.off.is_some(),
        Kind::Mirror => wish.mirror.is_some(),
        Kind::Flip => wish.flipped.is_some(),
        Kind::Main => false,
    })
}

pub fn mode_wished(wishes: &[Wish], name: &str) -> Option<bach_model::Wanted> {
    named(wishes, name).and_then(|wish| wish.mode)
}

pub fn position_wished(wishes: &[Wish], name: &str) -> Option<Point> {
    named(wishes, name).and_then(|wish| wish.position)
}

pub fn off_wished(wishes: &[Wish], name: &str) -> bool {
    named(wishes, name).is_some_and(|wish| wish.off == Some(true))
}

pub fn hertz(millihertz: u32) -> String {
    let (whole, rest) = (millihertz / 1_000, millihertz % 1_000);
    if rest == 0 {
        return whole.to_string();
    }
    let rest = format!("{rest:03}");
    format!("{whole}.{}", rest.trim_end_matches('0'))
}

pub fn turn_wished(wishes: &[Wish], called: &Called) -> Turn {
    wished(wishes, called)
        .and_then(|wish| wish.turn)
        .unwrap_or_default()
}

pub fn flip_wished(wishes: &[Wish], called: &Called) -> bool {
    wished(wishes, called).and_then(|wish| wish.flipped) == Some(true)
}

pub fn shape(wishes: &[Wish], called: Option<&Called>, pixels: Size) -> Look {
    let wish = called.and_then(|called| wished(wishes, called));
    let asked = wish.and_then(|wish| wish.scale);
    Look {
        scale: asked.unwrap_or_else(|| guess(pixels, called.and_then(|called| called.millimetres))),
        turn: called
            .map(|called| turn_wished(wishes, called))
            .unwrap_or_default(),
        flipped: called.is_some_and(|called| flip_wished(wishes, called)),
        guessed: asked.is_none(),
        shows: Shows::Own,
    }
}

fn socket<M>(picture: &Picture<M>, port: &Port<M>) -> bach_model::Port {
    let own = (port.facts.kind, port.facts.number);
    let (kind, number, chain) = match port.facts.path.as_deref().and_then(behind) {
        Some((hub, chain)) => match picture.ports.iter().find(|other| other.id == hub) {
            Some(hub) => (hub.facts.kind, hub.facts.number, chain),
            None => (own.0, own.1, chain),
        },
        None => (own.0, own.1, Vec::new()),
    };
    bach_model::Port {
        card: picture.card.clone(),
        kind,
        number,
        chain,
    }
}

pub fn behind(path: &str) -> Option<(u32, Vec<u32>)> {
    let mut parts = path.strip_prefix("mst:")?.split('-');
    let hub = parts.next()?.parse().ok()?;
    let chain = parts
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<u32>>>()?;
    (!chain.is_empty()).then_some((hub, chain))
}

pub trait Properties {
    fn of(&self, connector: u32) -> Result<Vec<(u32, u64)>, String>;
    fn name(&self, property: u32) -> Result<String, String>;
    fn blob(&self, blob: u64) -> Result<Vec<u8>, String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    Edid,
    Path,
    Link,
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub edid: Option<Vec<u8>>,
    pub path: Option<String>,
    pub stamp: (u64, u64),
    pub broken_link: bool,
}

#[derive(Debug, Default)]
pub struct Named {
    known: BTreeMap<u32, Wanted>,
}

impl Named {
    pub fn read(&mut self, hardware: &impl Properties, connector: u32) -> Result<Said, String> {
        let (stamp, link) = self.properties(hardware, connector)?;
        let mut said = Said {
            stamp,
            broken_link: link == LINK_BAD,
            ..Said::default()
        };
        if stamp.0 != 0 {
            let mut bytes = hardware.blob(stamp.0)?;
            bytes.truncate(EDID_KEPT);
            said.edid = Some(bytes);
        }
        if stamp.1 != 0 {
            said.path = told(&hardware.blob(stamp.1)?);
        }
        Ok(said)
    }

    pub fn stamp(
        &mut self,
        hardware: &impl Properties,
        connector: u32,
    ) -> Result<(u64, u64), String> {
        self.properties(hardware, connector).map(|(stamp, _)| stamp)
    }

    fn properties(
        &mut self,
        hardware: &impl Properties,
        connector: u32,
    ) -> Result<((u64, u64), u64), String> {
        let mut stamp = (0, 0);
        let mut link = LINK_GOOD;
        for (property, value) in hardware.of(connector)? {
            let wanted = match self.known.get(&property) {
                Some(wanted) => *wanted,
                None => {
                    let wanted = match hardware.name(property)?.as_str() {
                        "EDID" => Wanted::Edid,
                        "PATH" => Wanted::Path,
                        LINK_STATUS => Wanted::Link,
                        _ => Wanted::Other,
                    };
                    if self.known.len() < NAMES_KEPT {
                        self.known.insert(property, wanted);
                    }
                    wanted
                }
            };
            match wanted {
                Wanted::Edid => stamp.0 = value,
                Wanted::Path => stamp.1 = value,
                Wanted::Link => link = value,
                Wanted::Other => {}
            }
        }
        Ok((stamp, link))
    }
}

fn told(bytes: &[u8]) -> Option<String> {
    let text = bytes.split(|byte| *byte == 0).next()?;
    if text.len() > PATH_KEPT {
        return None;
    }
    std::str::from_utf8(text).ok().map(str::to_string)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Directory<M> {
    monitors: BTreeMap<u32, (MonitorId, Vec<M>, Vec<M>)>,
    issued: u32,
}

impl<M> Default for Directory<M> {
    fn default() -> Self {
        Self {
            monitors: BTreeMap::new(),
            issued: 0,
        }
    }
}

impl<M: Clone + PartialEq> Directory<M> {
    pub fn forget(&mut self) {
        self.monitors.clear();
    }

    pub fn snapshot(
        &mut self,
        picture: &Picture<M>,
        ordered: &Picture<M>,
        lit: &[ConnectorId],
        describe: impl Fn(&M) -> Mode,
    ) -> Snapshot {
        let mut seen = BTreeMap::new();
        let mut connectors = Vec::new();
        for port in &picture.ports {
            let monitor = port.modes.as_ref().map(|modes| {
                let told = ordered
                    .ports
                    .iter()
                    .find(|other| other.id == port.id)
                    .and_then(|other| other.modes.as_ref())
                    .unwrap_or(modes);
                let id = match self.monitors.get(&port.id) {
                    Some((id, known, before))
                        if known == modes
                            && (before == told || lit.contains(&ConnectorId(port.id))) =>
                    {
                        *id
                    }
                    _ => {
                        self.issued = self.issued.wrapping_add(1);
                        MonitorId(self.issued)
                    }
                };
                seen.insert(port.id, (id, modes.clone(), told.clone()));
                MonitorReport {
                    id,
                    modes: told.iter().map(&describe).collect(),
                }
            });
            connectors.push(ConnectorReport {
                id: ConnectorId(port.id),
                crtcs: port.crtcs.iter().copied().map(CrtcId).collect(),
                monitor,
                link: if port.broken_link {
                    Link::Bad
                } else {
                    Link::Good
                },
            });
        }
        self.monitors = seen;
        Snapshot {
            crtcs: picture.crtcs.iter().copied().map(CrtcId).collect(),
            connectors,
        }
    }

    pub fn mode(
        &self,
        connector: ConnectorId,
        wanted: Mode,
        describe: impl Fn(&M) -> Mode,
    ) -> Option<M> {
        let (_, modes, _) = self.monitors.get(&connector.0)?;
        modes.iter().find(|mode| describe(mode) == wanted).cloned()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Probing {
    asked: u64,
    done: u64,
}

impl Probing {
    pub fn something_changed(&mut self) {
        self.asked = self.asked.saturating_add(1);
    }

    pub fn asked(&self) -> u64 {
        self.asked
    }

    pub fn owed(&self) -> bool {
        self.asked > self.done
    }

    pub fn probed(&mut self, asked_then: u64) {
        self.done = self.done.max(asked_then);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub card: CardId,
    pub scan: ScanId,
    pub asked: u64,
    pub probe_all: bool,
    pub probe: Vec<u32>,
}

pub const REREADS: [u64; 4] = [500, 500, 1_000, 2_000];
const REREADS_KEPT: usize = 16;

#[derive(Debug, Default)]
pub struct Rereads {
    waiting: BTreeMap<u32, (Time, usize)>,
}

impl Rereads {
    pub fn seen<M>(&mut self, picture: &Picture<M>, now: Time) {
        let unnamed: Vec<u32> = picture
            .ports
            .iter()
            .filter(|port| port.modes.is_some())
            .filter(|port| port.facts.edid.as_deref().and_then(Key::read).is_none())
            .map(|port| port.id)
            .collect();
        self.waiting.retain(|id, _| unnamed.contains(id));
        for id in unnamed {
            if self.waiting.len() >= REREADS_KEPT {
                break;
            }
            if let Some(gap) = REREADS.first() {
                self.waiting.entry(id).or_insert((now.after(*gap), 0));
            }
        }
    }

    pub fn due(&self, now: Time) -> Vec<u32> {
        self.waiting
            .iter()
            .filter(|(_, (at, done))| *done < REREADS.len() && *at <= now)
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn sent(&mut self, probed: &[u32], now: Time) {
        for id in probed {
            if let Some((at, done)) = self.waiting.get_mut(id) {
                *done = done.saturating_add(1);
                if let Some(gap) = REREADS.get(*done) {
                    *at = now.after(*gap);
                }
            }
        }
    }

    pub fn wake_at(&self, now: Time, raised: bool) -> Option<Time> {
        self.waiting
            .values()
            .filter(|(at, done)| *done < REREADS.len() && (!raised || *at > now))
            .map(|(at, _)| *at)
            .min()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer<M> {
    pub card: CardId,
    pub scan: ScanId,
    pub asked: u64,
    pub probed_all: bool,
    pub picture: Result<Picture<M>, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading<M> {
    pub connected: bool,
    pub crtcs: Vec<u32>,
    pub modes: Vec<M>,
    pub kind: u32,
    pub number: u32,
    pub millimetres: Option<(u32, u32)>,
}

pub trait Connectors<M> {
    fn card(&self) -> String;
    fn list(&self) -> Result<(Vec<u32>, Vec<u32>), String>;
    fn read(&mut self, connector: u32, probe: bool) -> Result<Reading<M>, String>;
    fn says(&mut self, connector: u32) -> Result<Said, String>;
    fn stamp(&mut self, connector: u32) -> Result<(u64, u64), String>;
}

pub fn look<M: PartialEq>(
    hardware: &mut impl Connectors<M>,
    probe_all: bool,
    probe: &[u32],
) -> Result<Picture<M>, String> {
    let (crtcs, connectors) = hardware.list()?;
    let mut ports = Vec::new();
    for id in connectors {
        let mut reading = hardware.read(id, false)?;
        if probe_all || probe.contains(&id) || !reading.connected || reading.modes.is_empty() {
            reading = hardware.read(id, true)?;
        }
        let said = if reading.connected {
            let said = hardware.says(id)?;
            if hardware.read(id, false)? != reading || hardware.stamp(id)? != said.stamp {
                return Err(format!("connector {id} changed while it was read"));
            }
            said
        } else {
            Said::default()
        };
        ports.push(Port {
            id,
            crtcs: reading.crtcs,
            modes: reading.connected.then_some(reading.modes),
            facts: Facts {
                kind: reading.kind,
                number: reading.number,
                edid: said.edid,
                path: said.path,
                millimetres: reading.millimetres,
            },
            broken_link: said.broken_link,
        });
    }
    for port in ports.iter().filter(|port| port.modes.is_some()) {
        let hub = port.facts.path.as_deref().and_then(behind);
        if let Some((hub, _)) = hub
            && !ports.iter().any(|other| other.id == hub)
        {
            return Err(format!(
                "connector {} sits behind connector {hub}, which the card does not list",
                port.id
            ));
        }
    }
    Ok(Picture {
        card: hardware.card(),
        crtcs,
        ports,
    })
}

pub fn patient<T>(
    attempts: u32,
    mut pause: impl FnMut(),
    mut attempt: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    let mut result = attempt();
    for _ in 1..attempts {
        if result.is_ok() {
            break;
        }
        pause();
        result = attempt();
    }
    result
}

pub const DOUBT: Duration = Duration::from_secs(1);
pub const GIVEN_BACK_HELD: Duration = Duration::from_secs(2);
pub const GIVEN_BACK_ASKED_EVERY: Duration = Duration::from_millis(100);
const DOUBTS: usize = 16;

#[derive(Debug, Default)]
pub struct Doubts {
    held: VecDeque<Held>,
}

#[derive(Debug)]
struct Held {
    at: Instant,
    failure: String,
    waits: bool,
}

impl Doubts {
    pub fn hold(&mut self, now: Instant, failure: String, waits: bool) -> Option<String> {
        self.held.push_back(Held {
            at: now,
            failure,
            waits,
        });
        if self.held.len() > DOUBTS {
            self.held.pop_front().map(|held| held.failure)
        } else {
            None
        }
    }

    pub fn explained(&mut self, now: Instant) -> Vec<String> {
        let unexplained = self.unexplained(now);
        self.held.clear();
        unexplained
    }

    pub fn card_gone(&mut self, now: Instant) -> Vec<String> {
        let unexplained = self.unexplained(now);
        self.held.retain(|held| held.waits);
        unexplained
    }

    pub fn unexplained(&mut self, now: Instant) -> Vec<String> {
        let mut due = Vec::new();
        self.held.retain(|held| {
            let ripe = !held.waits && now.saturating_duration_since(held.at) >= DOUBT;
            if ripe {
                due.push(held.failure.clone());
            }
            !ripe
        });
        due
    }

    pub fn rest(&mut self) -> Vec<String> {
        self.held.drain(..).map(|held| held.failure).collect()
    }
}

const SHORTEST_SLEEP: Duration = Duration::from_millis(50);
const READ_TOGETHER: Duration = Duration::from_millis(1);
pub const WAKE_UP_OVERDUE: Duration = Duration::from_secs(30);

pub fn asleep_total(
    awake_before: Duration,
    with_sleep: Duration,
    awake_after: Duration,
) -> Option<Duration> {
    (awake_after.saturating_sub(awake_before) <= READ_TOGETHER)
        .then(|| with_sleep.saturating_sub(awake_before))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Naps {
    asleep_total: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clocks {
    Unread,
    Steady,
    Jumped,
}

impl Naps {
    pub fn since(asleep_total: Duration) -> Naps {
        Naps {
            asleep_total: Some(asleep_total),
        }
    }

    pub fn read(&mut self, asleep_total: Option<Duration>) -> Clocks {
        let Some(asleep_total) = asleep_total else {
            return Clocks::Unread;
        };
        let before = self.asleep_total.replace(asleep_total);
        let jumped =
            before.is_some_and(|before| asleep_total.saturating_sub(before) >= SHORTEST_SLEEP);
        if jumped {
            Clocks::Jumped
        } else {
            Clocks::Steady
        }
    }

    pub fn forget(&mut self) {
        self.asleep_total = None;
    }
}

pub fn preferred_first<M: Clone>(modes: &[M], preferred: impl Fn(&M) -> bool) -> Vec<M> {
    let first = modes.iter().position(&preferred).unwrap_or(0);
    let mut ordered: Vec<M> = modes.iter().skip(first).take(1).cloned().collect();
    ordered.extend(
        modes
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != first)
            .map(|(_, mode)| mode.clone()),
    );
    ordered
}

pub fn refresh_mhz(clock_khz: u32, htotal: u32, vtotal: u32, whole_hz: u32) -> u32 {
    let pixels = u64::from(htotal).saturating_mul(u64::from(vtotal));
    if pixels == 0 {
        return whole_hz.saturating_mul(1_000);
    }
    let mhz = u64::from(clock_khz).saturating_mul(1_000_000) / pixels;
    u32::try_from(mhz).unwrap_or(u32::MAX)
}

pub fn clock(since_start: Duration) -> Time {
    Time(u64::try_from(since_start.as_millis()).unwrap_or(u64::MAX))
}

pub fn since_start(time: Time) -> Duration {
    Duration::from_millis(time.0)
}

pub fn wish_settings(wish: &Wish) -> Vec<Setting> {
    [
        wish.mode.map(Setting::Mode),
        wish.scale.map(Setting::Scale),
        wish.turn.map(Setting::Turn),
        wish.flipped.map(Setting::Flip),
        wish.position.map(Setting::Position),
        wish.off.map(Setting::Off),
        wish.mirror
            .clone()
            .map(|copied| Setting::Mirror(Some(copied))),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub fn name_of<'a>(names: &'a [bach_config::Name], monitor: &str) -> Option<&'a str> {
    names
        .iter()
        .find(|name| name.monitors.iter().any(|known| known == monitor))
        .map(|name| name.name.as_str())
}

pub fn stands_for<'a>(names: &'a [bach_config::Name], name: &str) -> Option<&'a [String]> {
    names
        .iter()
        .find(|known| known.name == name)
        .map(|known| known.monitors.as_slice())
}

fn numbered(given: &str, name: &str) -> bool {
    given == name
        || given
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|number| {
                !number.starts_with('0') && number.parse::<u16>().is_ok_and(|n| n >= 2)
            })
}

pub fn given_names(
    names: &[bach_config::Name],
    monitors: &[(PlaceId, String)],
    before: &[(PlaceId, String)],
) -> Vec<(PlaceId, String)> {
    let mut given: Vec<(PlaceId, String)> = Vec::new();
    let mut waiting: Vec<(PlaceId, &str)> = Vec::new();
    let reserved = |candidate: &str, name: &str| {
        (candidate != name && stands_for(names, candidate).is_some())
            || monitors.iter().any(|(_, monitor)| monitor == candidate)
    };
    for (place, monitor) in monitors {
        let Some(name) = name_of(names, monitor) else {
            continue;
        };
        let kept = before
            .iter()
            .find(|(known, held)| known == place && numbered(held, name))
            .map(|(_, held)| held)
            .filter(|held| !reserved(held, name))
            .filter(|held| !given.iter().any(|(_, taken)| taken == *held));
        match kept {
            Some(held) => given.push((*place, held.clone())),
            None => waiting.push((*place, name)),
        }
    }
    waiting.sort_by_key(|(place, _)| *place);
    let most = names.len() + 2 * monitors.len() + 1;
    for (place, name) in waiting {
        let free = (1..=most)
            .map(|number| match number {
                1 => name.to_string(),
                _ => format!("{name}-{number}"),
            })
            .find(|candidate| {
                !given.iter().any(|(_, taken)| taken == candidate) && !reserved(candidate, name)
            });
        if let Some(free) = free {
            given.push((place, free));
        }
    }
    given.sort_by_key(|(place, _)| *place);
    given
}

#[cfg(test)]
pub fn edid(number: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 256];
    bytes[..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
    bytes[8..10].copy_from_slice(&[0x10, 0xAC]);
    bytes[10..12].copy_from_slice(&0x4242u16.to_le_bytes());
    bytes[12..16].copy_from_slice(&number.to_le_bytes());
    bytes[16] = 12;
    bytes[17] = 34;
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str, monitors: &[&str]) -> bach_config::Name {
        bach_config::Name {
            name: name.to_string(),
            monitors: monitors.iter().map(|known| (*known).to_string()).collect(),
        }
    }

    fn here(monitors: &[(u64, &str)]) -> Vec<(PlaceId, String)> {
        monitors
            .iter()
            .map(|(place, monitor)| (PlaceId(*place), (*monitor).to_string()))
            .collect()
    }

    #[test]
    fn a_monitor_with_a_name_is_called_by_it_and_a_second_one_gets_a_number() {
        let names = [named("big", &["A", "B", "C"]), named("panel", &["P"])];
        assert_eq!(
            given_names(&names, &here(&[(1, "P"), (2, "A"), (3, "X")]), &[]),
            here(&[(1, "panel"), (2, "big")])
        );
        assert_eq!(
            given_names(&names, &here(&[(1, "B"), (2, "A"), (3, "C")]), &[]),
            here(&[(1, "big"), (2, "big-2"), (3, "big-3")])
        );
        assert_eq!(given_names(&[], &here(&[(1, "A")]), &[]), Vec::new());
    }

    #[test]
    fn a_name_once_given_stays_while_its_monitor_stays() {
        let names = [named("big", &["A", "B"])];
        let first = given_names(&names, &here(&[(1, "A"), (2, "B")]), &[]);
        assert_eq!(first, here(&[(1, "big"), (2, "big-2")]));
        let later = given_names(&names, &here(&[(2, "B")]), &first);
        assert_eq!(later, here(&[(2, "big-2")]), "never renamed while it stays");
        let back = given_names(&names, &here(&[(2, "B"), (3, "A")]), &later);
        assert_eq!(back, here(&[(2, "big-2"), (3, "big")]));
        let renamed = [named("desk", &["A", "B"])];
        assert_eq!(
            given_names(&renamed, &here(&[(2, "B"), (3, "A")]), &back),
            here(&[(2, "desk"), (3, "desk-2")])
        );
    }

    #[test]
    fn a_number_never_makes_a_name_the_file_gives_or_a_monitor_carries() {
        let names = [named("big", &["A", "B", "C"]), named("big-2", &["D"])];
        assert_eq!(
            given_names(&names, &here(&[(1, "A"), (2, "B"), (3, "D")]), &[]),
            here(&[(1, "big"), (2, "big-3"), (3, "big-2")])
        );
        let names = [named("big", &["A", "B"])];
        assert_eq!(
            given_names(&names, &here(&[(1, "A"), (2, "B"), (3, "big-2")]), &[]),
            here(&[(1, "big"), (2, "big-3")])
        );
        let names = [named("big", &["A", "B", "C"]), named("big-2", &["D"])];
        let before = here(&[(1, "big"), (2, "big-2")]);
        assert_eq!(
            given_names(&names, &here(&[(1, "A"), (2, "B")]), &before),
            here(&[(1, "big"), (2, "big-3")]),
            "a kept name the file now gives is given up"
        );
        assert!(numbered("big-12", "big"));
        assert!(!numbered("big-1", "big"));
        assert!(!numbered("big-02", "big"));
        assert!(!numbered("bigger", "big"));
        assert!(!numbered("big-", "big"));
    }

    #[test]
    fn new_names_go_in_the_order_of_the_places() {
        let names = [named("big", &["A", "B", "C"])];
        assert_eq!(
            given_names(&names, &here(&[(3, "C"), (1, "B"), (2, "A")]), &[]),
            here(&[(1, "big"), (2, "big-2"), (3, "big-3")])
        );
    }

    #[test]
    fn a_number_is_found_past_as_many_names_as_the_file_takes() {
        let mut names = vec![named("big", &["A", "B"])];
        for number in 2..=64 {
            names.push(named(&format!("big-{number}"), &[&format!("M{number}")]));
        }
        assert_eq!(
            given_names(&names, &here(&[(1, "A"), (2, "B")]), &[]),
            here(&[(1, "big"), (2, "big-65")])
        );
    }

    type Fake = (u32, u32);

    fn describe(mode: &Fake) -> Mode {
        Mode {
            width: mode.0,
            height: mode.1,
            refresh_mhz: 60_000,
        }
    }

    fn port(id: u32, modes: Option<Vec<Fake>>) -> Port<Fake> {
        Port {
            id,
            crtcs: vec![40, 41],
            modes,
            facts: Facts::default(),
            broken_link: false,
        }
    }

    fn picture(ports: Vec<Port<Fake>>) -> Picture<Fake> {
        Picture {
            card: "pci-0000:00:02.0".to_string(),
            crtcs: vec![40, 41],
            ports,
        }
    }

    fn monitor(snapshot: &Snapshot, connector: u32) -> Option<MonitorId> {
        snapshot
            .connectors
            .iter()
            .find(|c| c.id == ConnectorId(connector))
            .and_then(|c| c.monitor.as_ref())
            .map(|m| m.id)
    }

    #[test]
    fn a_picture_becomes_a_snapshot_with_the_same_numbers() {
        let mut directory = Directory::default();
        let seen = picture(vec![
            port(7, Some(vec![(1920, 1080), (1280, 720)])),
            port(8, None),
        ]);
        let snapshot = directory.snapshot(&seen, &seen, &[], describe);
        assert_eq!(snapshot.crtcs, vec![CrtcId(40), CrtcId(41)]);
        assert_eq!(snapshot.connectors.len(), 2);
        let first = &snapshot.connectors[0];
        assert_eq!(first.id, ConnectorId(7));
        assert_eq!(first.crtcs, vec![CrtcId(40), CrtcId(41)]);
        let modes = &first.monitor.as_ref().unwrap().modes;
        assert_eq!(modes.len(), 2);
        assert_eq!((modes[0].width, modes[0].height), (1920, 1080));
        assert_eq!(snapshot.connectors[1].monitor, None);
    }

    #[test]
    fn a_broken_link_reaches_the_snapshot_and_keeps_the_monitors_number() {
        let mut directory = Directory::default();
        let good = picture(vec![port(7, Some(vec![(1920, 1080)]))]);
        let first = directory.snapshot(&good, &good, &[], describe);
        assert_eq!(first.connectors[0].link, Link::Good);
        let mut bad = good.clone();
        bad.ports[0].broken_link = true;
        let second = directory.snapshot(&bad, &bad, &[], describe);
        assert_eq!(second.connectors[0].link, Link::Bad);
        assert_eq!(monitor(&first, 7), monitor(&second, 7));
    }

    #[test]
    fn a_broken_link_with_changed_modes_is_a_new_monitor_to_light_anew() {
        let mut directory = Directory::default();
        let good = picture(vec![port(7, Some(vec![(1920, 1080), (1280, 720)]))]);
        let first = directory.snapshot(&good, &good, &[], describe);
        let mut bad = picture(vec![port(7, Some(vec![(1280, 720), (1920, 1080)]))]);
        bad.ports[0].broken_link = true;
        let second = directory.snapshot(&bad, &bad, &[], describe);
        assert_eq!(second.connectors[0].link, Link::Bad);
        assert_ne!(monitor(&first, 7), monitor(&second, 7));
    }

    #[test]
    fn a_monitor_keeps_its_number_while_it_stays_plugged_in_unchanged() {
        let mut directory = Directory::default();
        let seen = picture(vec![port(7, Some(vec![(1920, 1080)]))]);
        let first = directory.snapshot(&seen, &seen, &[], describe);
        let second = directory.snapshot(&seen, &seen, &[], describe);
        assert!(monitor(&first, 7).is_some());
        assert_eq!(monitor(&first, 7), monitor(&second, 7));
    }

    #[test]
    fn a_monitor_seen_gone_comes_back_as_a_new_one() {
        let mut directory = Directory::default();
        let plugged = picture(vec![port(7, Some(vec![(1920, 1080)]))]);
        let first = directory.snapshot(&plugged, &plugged, &[], describe);
        let gone = directory.snapshot(
            &picture(vec![port(7, None)]),
            &picture(vec![port(7, None)]),
            &[],
            describe,
        );
        let back = directory.snapshot(&plugged, &plugged, &[], describe);
        assert_eq!(monitor(&gone, 7), None);
        assert_ne!(monitor(&first, 7), monitor(&back, 7));
    }

    #[test]
    fn a_changed_mode_list_counts_as_a_new_monitor() {
        let mut directory = Directory::default();
        let (one, other) = (
            picture(vec![port(7, Some(vec![(1920, 1080)]))]),
            picture(vec![port(7, Some(vec![(1280, 720)]))]),
        );
        let first = directory.snapshot(&one, &one, &[], describe);
        let second = directory.snapshot(&other, &other, &[], describe);
        assert_ne!(monitor(&first, 7), monitor(&second, 7));
    }

    #[test]
    fn modes_the_settings_put_in_another_order_keep_the_number_of_a_monitor_that_is_lit() {
        let mut directory = Directory::default();
        let seen = picture(vec![port(7, Some(vec![(1920, 1080), (1280, 720)]))]);
        let first = directory.snapshot(&seen, &seen, &[], describe);
        let ordered = picture(vec![port(7, Some(vec![(1280, 720), (1920, 1080)]))]);
        let second = directory.snapshot(&seen, &ordered, &[ConnectorId(7)], describe);
        assert_eq!(monitor(&first, 7), monitor(&second, 7));
        let told = |snapshot: &Snapshot| {
            snapshot.connectors[0]
                .monitor
                .as_ref()
                .map(|monitor| monitor.modes.clone())
        };
        assert_eq!(
            told(&first),
            Some(vec![describe(&(1920, 1080)), describe(&(1280, 720))])
        );
        assert_eq!(
            told(&second),
            Some(vec![describe(&(1280, 720)), describe(&(1920, 1080))])
        );
        let third = directory.snapshot(&seen, &seen, &[ConnectorId(7)], describe);
        assert_eq!(monitor(&first, 7), monitor(&third, 7));
        assert_eq!(told(&third), told(&first));
        let fourth = directory.snapshot(&seen, &ordered, &[ConnectorId(8)], describe);
        assert_ne!(
            monitor(&third, 7),
            monitor(&fourth, 7),
            "a monitor that is not lit starts afresh with the order the settings want"
        );
        assert_eq!(told(&fourth), told(&second));
        let fifth = directory.snapshot(&seen, &ordered, &[], describe);
        assert_eq!(
            monitor(&fourth, 7),
            monitor(&fifth, 7),
            "the same order again"
        );
        assert_eq!(
            directory.mode(ConnectorId(7), describe(&(1280, 720)), describe),
            Some((1280, 720))
        );
    }

    #[test]
    fn two_monitors_never_share_a_number() {
        let mut directory = Directory::default();
        let seen = picture(vec![
            port(7, Some(vec![(1920, 1080)])),
            port(8, Some(vec![(1920, 1080)])),
        ]);
        let snapshot = directory.snapshot(&seen, &seen, &[], describe);
        assert_ne!(monitor(&snapshot, 7), monitor(&snapshot, 8));
    }

    #[test]
    fn a_mode_is_found_again_only_on_the_connector_that_offered_it() {
        let mut directory = Directory::default();
        let seen = picture(vec![
            port(7, Some(vec![(1920, 1080), (1280, 720)])),
            port(8, None),
        ]);
        directory.snapshot(&seen, &seen, &[], describe);
        let wanted = describe(&(1280, 720));
        assert_eq!(
            directory.mode(ConnectorId(7), wanted, describe),
            Some((1280, 720))
        );
        assert_eq!(directory.mode(ConnectorId(8), wanted, describe), None);
        assert_eq!(directory.mode(ConnectorId(9), wanted, describe), None);
        let unknown = describe(&(640, 480));
        assert_eq!(directory.mode(ConnectorId(7), unknown, describe), None);

        directory.snapshot(
            &picture(vec![port(7, None)]),
            &picture(vec![port(7, None)]),
            &[],
            describe,
        );
        assert_eq!(directory.mode(ConnectorId(7), wanted, describe), None);
    }

    #[test]
    fn a_full_probe_is_owed_until_one_that_started_after_the_last_change_ends() {
        let mut probing = Probing::default();
        assert!(!probing.owed());
        probing.something_changed();
        assert!(probing.owed());
        let first_scan = probing.asked();
        probing.something_changed();
        probing.probed(first_scan);
        assert!(probing.owed());
        probing.probed(probing.asked());
        assert!(!probing.owed());
        probing.probed(first_scan);
        assert!(!probing.owed());
    }

    #[test]
    fn the_time_asleep_is_only_taken_from_clocks_read_at_the_same_moment() {
        let ms = Duration::from_millis;
        assert_eq!(
            asleep_total(ms(5_000), ms(65_000), ms(5_000)),
            Some(ms(60_000))
        );
        assert_eq!(
            asleep_total(ms(5_000), ms(65_000), ms(5_001)),
            Some(ms(60_000))
        );
        assert_eq!(asleep_total(ms(5_000), ms(65_060), ms(5_060)), None);
        assert_eq!(asleep_total(ms(5_000), ms(5_000), ms(5_000)), Some(ms(0)));
        assert_eq!(asleep_total(ms(5_000), ms(4_999), ms(5_000)), Some(ms(0)));
    }

    #[test]
    fn a_sleep_shows_as_a_jump_in_the_time_spent_asleep() {
        let ms = |ms| Some(Duration::from_millis(ms));
        let mut naps = Naps::default();
        assert_eq!(naps.read(ms(100_000)), Clocks::Steady);
        assert_eq!(naps.read(ms(100_000)), Clocks::Steady);
        assert_eq!(naps.read(ms(100_049)), Clocks::Steady);
        assert_eq!(naps.read(ms(100_000)), Clocks::Steady);
        assert_eq!(naps.read(ms(100_050)), Clocks::Jumped);
        assert_eq!(naps.read(ms(100_050)), Clocks::Steady);
        assert_eq!(naps.read(ms(4_000_000)), Clocks::Jumped);
        assert_eq!(naps.read(ms(3_000_000)), Clocks::Steady);
        assert_eq!(naps.read(ms(3_000_000)), Clocks::Steady);
        assert_eq!(naps.read(None), Clocks::Unread);
        assert_eq!(naps.read(ms(3_000_050)), Clocks::Jumped);
        naps.forget();
        assert_eq!(naps.read(None), Clocks::Unread);
        assert_eq!(naps.read(ms(9_000_000)), Clocks::Steady);
        assert_eq!(naps.read(ms(9_000_050)), Clocks::Jumped);

        for (now, clocks) in [
            (100_049, Clocks::Steady),
            (100_050, Clocks::Jumped),
            (99_000, Clocks::Steady),
        ] {
            let mut naps = Naps::since(Duration::from_millis(100_000));
            assert_eq!(naps.read(None), Clocks::Unread);
            assert_eq!(naps.read(ms(now)), clocks);
        }
    }

    #[test]
    fn the_preferred_mode_comes_first_and_the_rest_keep_their_order() {
        let modes = [1, 2, 3, 4];
        assert_eq!(preferred_first(&modes, |m| *m == 3), vec![3, 1, 2, 4]);
        assert_eq!(preferred_first(&modes, |m| *m == 1), vec![1, 2, 3, 4]);
        assert_eq!(preferred_first(&modes, |_| false), vec![1, 2, 3, 4]);
        assert_eq!(preferred_first(&[] as &[u8], |_| true), Vec::<u8>::new());
    }

    #[test]
    fn the_refresh_rate_comes_from_the_timings() {
        assert_eq!(refresh_mhz(148_500, 2200, 1125, 60), 60_000);
        assert_eq!(refresh_mhz(148_352, 2200, 1125, 60), 59_940);
        assert_eq!(refresh_mhz(0, 0, 0, 75), 75_000);
        assert_eq!(refresh_mhz(u32::MAX, 1, 1, 60), u32::MAX);
    }

    #[test]
    fn the_clock_counts_milliseconds_since_the_start() {
        assert_eq!(clock(Duration::from_millis(1_500)), Time(1_500));
        assert_eq!(since_start(Time(1_500)), Duration::from_millis(1_500));
        assert_eq!(clock(Duration::MAX), Time(u64::MAX));
    }

    #[test]
    fn a_failure_is_forgiven_only_if_the_seat_is_lost_within_a_second() {
        let start = Instant::now();
        let mut doubts = Doubts::default();
        assert_eq!(doubts.hold(start, "early".to_string(), false), None);
        assert_eq!(
            doubts.hold(
                start + Duration::from_millis(600),
                "late".to_string(),
                false
            ),
            None
        );
        assert!(
            doubts
                .unexplained(start + Duration::from_millis(999))
                .is_empty()
        );
        assert_eq!(doubts.unexplained(start + DOUBT), vec!["early".to_string()]);
        assert!(doubts.explained(start + DOUBT).is_empty());
        assert!(doubts.unexplained(start + DOUBT * 5).is_empty());
        assert!(doubts.rest().is_empty());
    }

    #[test]
    fn a_failure_older_than_a_second_is_reported_even_when_the_seat_is_lost_then() {
        let start = Instant::now();
        let mut doubts = Doubts::default();
        doubts.hold(start, "old".to_string(), false);
        doubts.hold(
            start + Duration::from_millis(900),
            "fresh".to_string(),
            false,
        );
        assert_eq!(
            doubts.explained(start + Duration::from_millis(1_200)),
            vec!["old".to_string()]
        );
        assert!(doubts.rest().is_empty());
    }

    #[test]
    fn a_failure_the_seat_is_due_to_explain_waits_for_it_however_long() {
        let start = Instant::now();
        let mut doubts = Doubts::default();
        doubts.hold(start, "waits".to_string(), true);
        doubts.hold(start, "plain".to_string(), false);
        assert_eq!(
            doubts.unexplained(start + DOUBT * 10),
            vec!["plain".to_string()]
        );
        assert!(doubts.explained(start + DOUBT * 10).is_empty());
        assert!(doubts.rest().is_empty());
    }

    #[test]
    fn a_failure_the_seat_never_explains_is_reported_in_the_end() {
        let start = Instant::now();
        let mut doubts = Doubts::default();
        doubts.hold(start, "waits".to_string(), true);
        assert!(doubts.unexplained(start + DOUBT * 10).is_empty());
        assert_eq!(doubts.rest(), vec!["waits".to_string()]);
    }

    #[test]
    fn a_card_that_goes_away_explains_its_last_second_and_leaves_the_seat_its_failures() {
        let start = Instant::now();
        let mut doubts = Doubts::default();
        doubts.hold(start, "old".to_string(), false);
        doubts.hold(start, "waits".to_string(), true);
        doubts.hold(
            start + Duration::from_millis(1_500),
            "fresh".to_string(),
            false,
        );
        assert_eq!(
            doubts.card_gone(start + Duration::from_secs(2)),
            vec!["old".to_string()]
        );
        assert_eq!(doubts.rest(), vec!["waits".to_string()]);
        doubts.hold(start, "waits".to_string(), true);
        assert!(doubts.card_gone(start + DOUBT * 5).is_empty());
        assert!(doubts.explained(start + DOUBT * 6).is_empty());
        assert!(doubts.rest().is_empty());
    }

    #[test]
    fn failures_nobody_explained_are_all_reported_in_the_end() {
        let start = Instant::now();
        let mut doubts = Doubts::default();
        doubts.hold(start, "one".to_string(), false);
        doubts.hold(start, "two".to_string(), false);
        assert_eq!(doubts.rest(), vec!["one".to_string(), "two".to_string()]);
        assert!(doubts.rest().is_empty());
    }

    #[test]
    fn only_so_many_failures_wait_and_the_oldest_is_reported_first() {
        let start = Instant::now();
        let mut doubts = Doubts::default();
        for number in 0..DOUBTS {
            assert_eq!(doubts.hold(start, number.to_string(), false), None);
        }
        assert_eq!(
            doubts.hold(start, "one too many".to_string(), true),
            Some("0".to_string())
        );
        assert_eq!(doubts.rest().len(), DOUBTS);
    }

    struct Sockets {
        readings: Vec<(u32, Reading<Fake>)>,
        said: Vec<(u32, Said)>,
        unplugged_while_read: Option<u32>,
        swapped_while_read: Option<u32>,
        failing: std::cell::RefCell<Vec<(u32, bool)>>,
        asked: std::cell::RefCell<Vec<(u32, bool)>>,
    }

    impl Sockets {
        fn new(readings: Vec<(u32, bool)>) -> Sockets {
            Sockets {
                readings: readings
                    .into_iter()
                    .map(|(id, connected)| {
                        let reading = Reading {
                            connected,
                            crtcs: vec![40],
                            modes: vec![(1920, 1080)],
                            kind: 11,
                            number: id,
                            millimetres: None,
                        };
                        (id, reading)
                    })
                    .collect(),
                said: Vec::new(),
                unplugged_while_read: None,
                swapped_while_read: None,
                failing: std::cell::RefCell::new(Vec::new()),
                asked: std::cell::RefCell::new(Vec::new()),
            }
        }

        fn fail_once(&self, connector: u32, probe: bool) {
            self.failing.borrow_mut().push((connector, probe));
        }

        fn saying(mut self, connector: u32, edid: Option<Vec<u8>>, path: Option<&str>) -> Sockets {
            let said = Said {
                edid,
                path: path.map(str::to_string),
                stamp: (u64::from(connector) * 10, u64::from(path.is_some())),
                broken_link: false,
            };
            self.said.push((connector, said));
            self
        }
    }

    impl Connectors<Fake> for Sockets {
        fn card(&self) -> String {
            "pci-0000:00:02.0".to_string()
        }

        fn list(&self) -> Result<(Vec<u32>, Vec<u32>), String> {
            Ok((vec![40], self.readings.iter().map(|(id, _)| *id).collect()))
        }

        fn read(&mut self, connector: u32, probe: bool) -> Result<Reading<Fake>, String> {
            self.asked.borrow_mut().push((connector, probe));
            let mut failing = self.failing.borrow_mut();
            if let Some(index) = failing.iter().position(|f| *f == (connector, probe)) {
                failing.remove(index);
                return Err(format!("connector {connector} cannot be read"));
            }
            self.readings
                .iter()
                .find(|(id, _)| *id == connector)
                .map(|(_, reading)| reading.clone())
                .ok_or_else(|| format!("no connector {connector}"))
        }

        fn says(&mut self, connector: u32) -> Result<Said, String> {
            let said = self
                .said
                .iter()
                .find(|(id, _)| *id == connector)
                .map(|(_, said)| said.clone())
                .unwrap_or_default();
            if self.unplugged_while_read == Some(connector) {
                self.unplugged_while_read = None;
                for (id, reading) in &mut self.readings {
                    if *id == connector {
                        reading.connected = false;
                    }
                }
                return Ok(Said::default());
            }
            if self.swapped_while_read == Some(connector) {
                self.swapped_while_read = None;
                for (id, said) in &mut self.said {
                    if *id == connector {
                        said.stamp.0 += 1;
                    }
                }
            }
            Ok(said)
        }

        fn stamp(&mut self, connector: u32) -> Result<(u64, u64), String> {
            Ok(self
                .said
                .iter()
                .find(|(id, _)| *id == connector)
                .map(|(_, said)| said.stamp)
                .unwrap_or_default())
        }
    }

    #[test]
    fn a_periodic_look_asks_afresh_only_the_empty_connectors() {
        let mut sockets = Sockets::new(vec![(7, true), (8, false)]);
        let seen = look(&mut sockets, false, &[]).unwrap();
        assert_eq!(
            *sockets.asked.borrow(),
            vec![(7, false), (7, false), (8, false), (8, true)]
        );
        assert_eq!(seen.ports[0].modes, Some(vec![(1920, 1080)]));
        assert_eq!(seen.ports[1].modes, None);

        sockets.asked.borrow_mut().clear();
        look(&mut sockets, true, &[]).unwrap();
        assert_eq!(
            *sockets.asked.borrow(),
            vec![(7, false), (7, true), (7, false), (8, false), (8, true)]
        );
    }

    #[test]
    fn a_look_asks_afresh_only_the_lit_connectors_it_names() {
        let mut sockets = Sockets::new(vec![(7, true), (8, true), (9, true)]);
        look(&mut sockets, false, &[7, 9]).unwrap();
        assert_eq!(
            *sockets.asked.borrow(),
            vec![
                (7, false),
                (7, true),
                (7, false),
                (8, false),
                (8, false),
                (9, false),
                (9, true),
                (9, false)
            ]
        );
    }

    #[test]
    fn a_connector_that_cannot_be_read_fails_the_look_and_is_not_seen_as_unplugged() {
        let mut sockets = Sockets::new(vec![(7, true), (8, true)]);
        sockets.fail_once(8, false);
        assert!(look(&mut sockets, false, &[]).is_err());
        let seen = look(&mut sockets, false, &[]).unwrap();
        assert_eq!(seen.ports.len(), 2);
        assert!(seen.ports.iter().all(|port| port.modes.is_some()));
    }

    #[test]
    fn a_connector_that_is_connected_but_shows_no_modes_is_asked_afresh() {
        let mut sockets = Sockets::new(vec![(7, true), (8, true)]);
        sockets.readings[1].1.modes.clear();
        look(&mut sockets, false, &[]).unwrap();
        assert_eq!(
            *sockets.asked.borrow(),
            vec![(7, false), (7, false), (8, false), (8, true), (8, false)]
        );
    }

    #[test]
    fn a_look_carries_what_each_connected_monitor_says() {
        let mut sockets = Sockets::new(vec![(7, true), (8, false)])
            .saying(7, Some(edid(77)), None)
            .saying(8, Some(edid(78)), None);
        let seen = look(&mut sockets, false, &[]).unwrap();
        assert_eq!(
            seen.ports[0].facts,
            Facts {
                kind: 11,
                number: 7,
                edid: Some(edid(77)),
                path: None,
                millimetres: None,
            }
        );
        assert_eq!(seen.ports[1].facts.edid, None);
        assert_eq!(seen.ports[1].facts.number, 8);
    }

    #[test]
    fn a_monitor_unplugged_while_it_is_read_fails_the_look_and_is_not_taken_for_one_without_an_edid()
     {
        let mut sockets = Sockets::new(vec![(7, true)]).saying(7, Some(edid(77)), None);
        sockets.unplugged_while_read = Some(7);
        assert_eq!(
            look(&mut sockets, false, &[]),
            Err("connector 7 changed while it was read".to_string())
        );
        let seen = look(&mut sockets, false, &[]).unwrap();
        assert_eq!(seen.ports[0].modes, None);
    }

    #[test]
    fn an_edid_replaced_while_it_was_read_fails_the_look() {
        let mut sockets = Sockets::new(vec![(7, true)]).saying(7, Some(edid(77)), None);
        sockets.swapped_while_read = Some(7);
        assert!(look(&mut sockets, false, &[]).is_err());
        let seen = look(&mut sockets, false, &[]).unwrap();
        assert_eq!(seen.ports[0].facts.edid, Some(edid(77)));
    }

    #[test]
    fn a_screen_behind_a_hub_the_card_does_not_list_fails_the_look() {
        let mut sockets = Sockets::new(vec![(50, true), (51, true)])
            .saying(50, None, Some("mst:35-1"))
            .saying(51, None, Some("mst:36-1"));
        assert_eq!(
            look(&mut sockets, false, &[]),
            Err("connector 50 sits behind connector 35, which the card does not list".to_string())
        );
        let mut listed = Sockets::new(vec![(35, false), (36, false), (50, true), (51, true)])
            .saying(50, None, Some("mst:35-1"))
            .saying(51, None, Some("mst:36-1"));
        let seen = look(&mut listed, false, &[]).unwrap();
        let found: Vec<Connected> = monitors(&seen).into_iter().map(|(_, m)| m).collect();
        assert_ne!(found[0].port, found[1].port);
        assert_eq!(found[0].port.chain, vec![1]);
        assert_eq!((found[0].port.number, found[1].port.number), (35, 36));
    }

    #[test]
    fn a_path_that_is_no_hub_path_leaves_the_connector_as_it_is() {
        let mut sockets = Sockets::new(vec![(50, true)]).saying(50, None, Some("usb:1-2"));
        let seen = look(&mut sockets, false, &[]).unwrap();
        let found: Vec<Connected> = monitors(&seen).into_iter().map(|(_, m)| m).collect();
        assert_eq!((found[0].port.kind, found[0].port.number), (11, 50));
        assert!(found[0].port.chain.is_empty());
    }

    #[test]
    fn a_failing_look_is_tried_a_bounded_number_of_times() {
        let mut pauses = 0;
        let mut tries = 0;
        let third: Result<u32, String> = patient(
            3,
            || pauses += 1,
            || {
                tries += 1;
                if tries < 3 {
                    Err("not yet".to_string())
                } else {
                    Ok(tries)
                }
            },
        );
        assert_eq!(third, Ok(3));
        assert_eq!(pauses, 2);

        let mut tries = 0;
        let never: Result<u32, String> = patient(
            3,
            || {},
            || {
                tries += 1;
                Err(format!("failure {tries}"))
            },
        );
        assert_eq!(never, Err("failure 3".to_string()));

        let mut tries = 0;
        let at_once: Result<u32, String> = patient(
            3,
            || {},
            || {
                tries += 1;
                Ok(tries)
            },
        );
        assert_eq!(at_once, Ok(1));
    }

    #[derive(Default)]
    struct Props {
        of: Vec<(u32, u64)>,
        names: Vec<(u32, &'static str)>,
        blobs: Vec<(u64, Vec<u8>)>,
        named: std::cell::Cell<usize>,
        unreadable: bool,
    }

    impl Properties for Props {
        fn of(&self, _: u32) -> Result<Vec<(u32, u64)>, String> {
            Ok(self.of.clone())
        }

        fn name(&self, property: u32) -> Result<String, String> {
            self.named.set(self.named.get() + 1);
            self.names
                .iter()
                .find(|(id, _)| *id == property)
                .map(|(_, name)| (*name).to_string())
                .ok_or_else(|| format!("no property {property}"))
        }

        fn blob(&self, blob: u64) -> Result<Vec<u8>, String> {
            if self.unreadable {
                return Err("the blob is gone".to_string());
            }
            self.blobs
                .iter()
                .find(|(id, _)| *id == blob)
                .map(|(_, bytes)| bytes.clone())
                .ok_or_else(|| format!("no blob {blob}"))
        }
    }

    fn props() -> Props {
        Props {
            of: vec![(1, 90), (2, 3), (3, 91)],
            names: vec![(1, "EDID"), (2, "DPMS"), (3, "PATH")],
            blobs: vec![(90, edid(77)), (91, b"mst:35-2-1\0".to_vec())],
            ..Props::default()
        }
    }

    #[test]
    fn what_a_monitor_says_is_found_by_the_names_of_the_properties() {
        let hardware = props();
        let mut named = Named::default();
        let said = named.read(&hardware, 35).unwrap();
        assert_eq!(
            said.edid
                .as_deref()
                .and_then(Key::read)
                .map(|key| key.maker),
            Some(*b"DEL")
        );
        assert_eq!(said.path.as_deref(), Some("mst:35-2-1"));
        assert_eq!(said.stamp, (90, 91));
        assert_eq!(named.stamp(&hardware, 35), Ok((90, 91)));
    }

    #[test]
    fn a_link_is_broken_only_when_its_link_status_says_so() {
        let mut hardware = props();
        assert!(!Named::default().read(&hardware, 35).unwrap().broken_link);
        hardware.of.push((4, LINK_GOOD));
        hardware.names.push((4, LINK_STATUS));
        assert!(!Named::default().read(&hardware, 35).unwrap().broken_link);
        hardware.of.pop();
        hardware.of.push((4, LINK_BAD));
        let mut named = Named::default();
        assert!(named.read(&hardware, 35).unwrap().broken_link);
        assert_eq!(named.stamp(&hardware, 35), Ok((90, 91)));
    }

    #[test]
    fn only_the_first_block_of_an_edid_is_kept() {
        let hardware = props();
        let said = Named::default().read(&hardware, 35).unwrap();
        assert_eq!(said.edid.map(|bytes| bytes.len()), Some(EDID_KEPT));
    }

    #[test]
    fn the_name_of_a_property_is_asked_once() {
        let hardware = props();
        let mut named = Named::default();
        named.read(&hardware, 35).unwrap();
        named.read(&hardware, 36).unwrap();
        assert_eq!(hardware.named.get(), 3);
    }

    #[test]
    fn no_more_than_a_fixed_number_of_names_is_remembered() {
        let ids: Vec<u32> = (1..=200).collect();
        let hardware = Props {
            of: ids.iter().map(|id| (*id, 0)).collect(),
            names: ids.iter().map(|id| (*id, "other")).collect(),
            ..Props::default()
        };
        let mut named = Named::default();
        named.read(&hardware, 35).unwrap();
        assert_eq!(named.known.len(), NAMES_KEPT);
        named.read(&hardware, 35).unwrap();
        assert_eq!(hardware.named.get(), 200 + 200 - NAMES_KEPT);
    }

    #[test]
    fn a_monitor_that_says_nothing_has_no_edid_and_no_path() {
        let hardware = Props {
            of: vec![(1, 0), (2, 3), (3, 0)],
            ..props()
        };
        assert_eq!(Named::default().read(&hardware, 35), Ok(Said::default()));
    }

    #[test]
    fn a_path_that_is_too_long_or_not_text_counts_as_none() {
        let mut long = vec![b'm'; PATH_KEPT + 1];
        long.push(0);
        for bytes in [long, vec![0xFF, 0xFE, 0x00]] {
            let hardware = Props {
                blobs: vec![(90, edid(77)), (91, bytes)],
                ..props()
            };
            let said = Named::default().read(&hardware, 35).unwrap();
            assert_eq!(said.path, None);
            assert_eq!(said.stamp.1, 91);
        }
    }

    #[test]
    fn what_cannot_be_read_fails_the_reading() {
        let hardware = Props {
            unreadable: true,
            ..props()
        };
        assert!(Named::default().read(&hardware, 35).is_err());
    }

    #[test]
    fn a_path_names_the_hub_connector_and_the_ports_behind_it() {
        assert_eq!(behind("mst:35-2-1"), Some((35, vec![2, 1])));
        assert_eq!(behind("mst:35-8"), Some((35, vec![8])));
        assert_eq!(behind("mst:35"), None);
        assert_eq!(behind("mst:"), None);
        assert_eq!(behind("mst:35-x"), None);
        assert_eq!(behind("mst:35--1"), None);
        assert_eq!(behind("xrandr:35-2"), None);
        assert_eq!(behind(""), None);
    }

    fn said_port(id: u32, facts: Facts, connected: bool) -> Port<Fake> {
        Port {
            id,
            crtcs: vec![40, 41],
            modes: connected.then(|| vec![(1920, 1080)]),
            facts,
            broken_link: false,
        }
    }

    #[test]
    fn a_monitor_is_known_by_its_edid_and_the_socket_it_is_in() {
        let seen = picture(vec![
            said_port(
                35,
                Facts {
                    kind: 10,
                    number: 2,
                    edid: Some(edid(77)),
                    path: None,
                    millimetres: None,
                },
                true,
            ),
            said_port(
                36,
                Facts {
                    kind: 11,
                    number: 1,
                    ..Facts::default()
                },
                true,
            ),
            said_port(
                37,
                Facts {
                    kind: 11,
                    number: 2,
                    edid: Some(edid(78)),
                    path: None,
                    millimetres: None,
                },
                false,
            ),
        ]);
        let found: Vec<Connected> = monitors(&seen).into_iter().map(|(_, m)| m).collect();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].key, Key::read(&edid(77)));
        assert_eq!(
            found[0].port,
            bach_model::Port {
                card: "pci-0000:00:02.0".to_string(),
                kind: 10,
                number: 2,
                chain: Vec::new(),
            }
        );
        assert_eq!(found[1].key, None);
        let sockets: Vec<u32> = monitors(&seen).into_iter().map(|(id, _)| id.0).collect();
        assert_eq!(sockets, vec![35, 36]);
        assert_eq!(found[1].port.kind, 11);
        assert_eq!(found[1].port.number, 1);
    }

    #[test]
    fn a_monitor_behind_a_hub_is_known_by_the_hubs_socket_and_the_way_through_the_hub() {
        let hub = Facts {
            kind: 10,
            number: 2,
            ..Facts::default()
        };
        let behind_it = |number: u32, path: &str| Facts {
            kind: 10,
            number,
            edid: None,
            path: Some(path.to_string()),
            millimetres: None,
        };
        let one_order = picture(vec![
            said_port(35, hub.clone(), false),
            said_port(50, behind_it(5, "mst:35-1"), true),
            said_port(51, behind_it(6, "mst:35-2"), true),
        ]);
        let other_order = picture(vec![
            said_port(35, hub, false),
            said_port(60, behind_it(9, "mst:35-2"), true),
            said_port(61, behind_it(8, "mst:35-1"), true),
        ]);
        let first: Vec<bach_model::Port> = monitors(&one_order)
            .into_iter()
            .map(|(_, m)| m.port)
            .collect();
        let mut second: Vec<bach_model::Port> = monitors(&other_order)
            .into_iter()
            .map(|(_, m)| m.port)
            .collect();
        second.sort();
        assert_eq!(first, second);
        assert_eq!((first[0].kind, first[0].number), (10, 2));
        assert_eq!(first[0].chain, vec![1]);
        assert_eq!(first[1].chain, vec![2]);
    }

    #[test]
    fn screens_behind_hubs_that_are_not_in_the_picture_are_not_taken_for_one_socket() {
        let behind_it = |number: u32, path: &str| Facts {
            kind: 10,
            number,
            edid: None,
            path: Some(path.to_string()),
            millimetres: None,
        };
        let seen = picture(vec![
            said_port(50, behind_it(5, "mst:35-1"), true),
            said_port(51, behind_it(6, "mst:36-1"), true),
        ]);
        let found: Vec<Connected> = monitors(&seen).into_iter().map(|(_, m)| m).collect();
        assert_ne!(found[0].port, found[1].port);
        assert_eq!((found[0].port.number, found[1].port.number), (5, 6));
        assert_eq!(found[0].port.chain, vec![1]);
    }
}

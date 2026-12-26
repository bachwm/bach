use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

use crate::contract::{
    Command, CommandId, ConnectorId, CrtcId, Drive, Event, InstanceId, Link, Mode, MonitorId,
    Outcome, ScanId, Snapshot, Time,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub rescan_every: u64,
    pub command_timeout: u64,
    pub scan_timeout: u64,
    pub first_backoff: u64,
    pub quick_retries: u32,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            rescan_every: 5_000,
            command_timeout: 1_000,
            scan_timeout: 1_000,
            first_backoff: 100,
            quick_retries: 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Discovered,
    Initializing,
    Active,
    Recovering,
    Suspended,
    Retiring,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Nothing,
    Lit { crtc: CrtcId, mode: Mode },
    Unknown { crtc: CrtcId },
}

impl Hold {
    pub fn crtc(self) -> Option<CrtcId> {
        match self {
            Hold::Nothing => None,
            Hold::Lit { crtc, .. } | Hold::Unknown { crtc } => Some(crtc),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub connector: ConnectorId,
    pub monitor: MonitorId,
    pub modes: Vec<Mode>,
    pub phase: Phase,
    pub hold: Hold,
    pub failures: u32,
    pub retry_at: Time,
    pub served: u64,
    pub link: Link,
    pub relit: Option<u64>,
    pub link_failures: u32,
    pub stalls: u32,
    pub lit_at: Time,
    pub rungs: Vec<Mode>,
    pub down: usize,
    pub sought: bool,
}

impl Output {
    pub fn wanted(&self) -> bool {
        self.phase != Phase::Retiring
    }

    pub fn aside(&self, quick_retries: u32) -> bool {
        self.wanted()
            && self.phase != Phase::Suspended
            && !self.showing()
            && self.tries() > quick_retries
    }

    pub fn tries(&self) -> u32 {
        self.failures.max(self.link_failures).max(self.stalls)
    }

    fn showing(&self) -> bool {
        matches!(self.hold, Hold::Lit { .. }) && self.link == Link::Good
    }

    fn aim(&self) -> Option<Mode> {
        self.rungs.get(self.down).copied()
    }

    fn calm(&self) -> bool {
        self.phase == Phase::Active
            && self.link == Link::Good
            && self.relit.is_none()
            && matches!(self.hold, Hold::Lit { mode, .. } if self.aim() == Some(mode))
    }

    fn afresh(&mut self) {
        self.down = 0;
        self.sought = false;
    }

    fn above(&self, mode: Mode, other: Mode) -> bool {
        let rung = |wanted: Mode| self.rungs.iter().position(|rung| *rung == wanted);
        matches!((rung(mode), rung(other)), (Some(upper), Some(lower)) if upper < lower)
    }

    fn forget_old_stalls(&mut self, config: Config, now: Time) {
        if matches!(self.hold, Hold::Lit { .. }) && now >= self.lit_at.after(config.rescan_every) {
            self.stalls = 0;
        }
    }

    fn refused(&mut self, config: Config, now: Time) -> bool {
        self.down = self.down.saturating_add(1);
        let no_rung_left = self.aim().is_none();
        if no_rung_left {
            self.down = 0;
            self.retry_at = now.after(config.rescan_every);
        }
        no_rung_left
    }

    fn saw_link(&mut self, scan: ScanId, link: Link, config: Config, now: Time) {
        if self.relit.is_some_and(|after| scan.0 < after) {
            return;
        }
        if link == Link::Good {
            self.link_failures = 0;
        } else if self.relit.is_some() {
            self.link_failures = self.link_failures.saturating_add(1);
            self.forget_old_stalls(config, now);
            let most = self.link_failures.max(self.failures).max(self.stalls);
            self.retry_at = self.retry_at.max(now.after(backoff(config, most)));
        }
        self.link = link;
        self.relit = None;
    }

    fn settle(&mut self) {
        if self.wanted() {
            self.phase = match self.hold {
                Hold::Nothing => Phase::Discovered,
                Hold::Lit { .. } => Phase::Active,
                Hold::Unknown { .. } => Phase::Recovering,
            };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Enable {
        crtc: CrtcId,
        mode: Mode,
    },
    Disable {
        crtc: CrtcId,
    },
    Test {
        crtc: CrtcId,
        mode: Mode,
        giver: InstanceId,
        lower: Mode,
    },
}

impl Action {
    pub fn crtc(self) -> CrtcId {
        match self {
            Action::Enable { crtc, .. } | Action::Disable { crtc } | Action::Test { crtc, .. } => {
                crtc
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Waiting,
    Asking,
    Giving,
    Given,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Room {
    wanted_by: InstanceId,
    giver: InstanceId,
    rung: usize,
    stage: Stage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InFlight {
    pub command: CommandId,
    pub instance: InstanceId,
    pub action: Action,
    pub sent_at: Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resetting {
    pub command: CommandId,
    pub sent_at: Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DisplayReset {
    in_flight: Option<Resetting>,
    failures: u32,
    retry_at: Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingScan {
    scan: ScanId,
    sent_at: Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Published {
    pub instance: InstanceId,
    pub connector: ConnectorId,
    pub monitor: MonitorId,
    pub crtc: CrtcId,
    pub mode: Mode,
    pub x: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    config: Config,
    paused: bool,
    asleep: bool,
    standby: bool,
    stale: bool,
    next_rescan: Time,
    scan: Option<PendingScan>,
    observed: Option<Snapshot>,
    outputs: BTreeMap<InstanceId, Output>,
    in_flight: Option<InFlight>,
    overtaken: bool,
    room: Option<Room>,
    reset: Option<DisplayReset>,
    next_id: u64,
    breaks: u32,
    whole_since: Option<Time>,
    scan_after: Time,
}

impl Model {
    pub fn new(config: Config, now: Time) -> Model {
        Model {
            config,
            paused: false,
            asleep: false,
            standby: false,
            stale: true,
            next_rescan: now.after(config.rescan_every),
            scan: None,
            observed: None,
            outputs: BTreeMap::new(),
            in_flight: None,
            overtaken: false,
            room: None,
            reset: Some(DisplayReset {
                in_flight: None,
                failures: 0,
                retry_at: now,
            }),
            next_id: 1,
            breaks: 0,
            whole_since: None,
            scan_after: now,
        }
    }

    pub fn stands_as(&self, other: &Model) -> bool {
        let Model {
            config,
            paused,
            asleep,
            standby,
            stale,
            next_rescan: _,
            scan: _,
            observed,
            outputs,
            in_flight,
            overtaken,
            room,
            reset,
            next_id: _,
            breaks,
            whole_since,
            scan_after,
        } = self;
        *config == other.config
            && *paused == other.paused
            && *asleep == other.asleep
            && *standby == other.standby
            && *stale == other.stale
            && *observed == other.observed
            && *outputs == other.outputs
            && *in_flight == other.in_flight
            && *overtaken == other.overtaken
            && *room == other.room
            && *reset == other.reset
            && *breaks == other.breaks
            && *whole_since == other.whole_since
            && *scan_after == other.scan_after
    }

    pub fn gated(&self) -> bool {
        self.paused || self.asleep
    }

    pub fn standby(&self) -> bool {
        self.standby
    }

    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    pub fn awaits(&self, scan: ScanId) -> bool {
        self.scan.map(|p| p.scan) == Some(scan)
    }

    pub fn quarantined(&self, instance: InstanceId) -> bool {
        self.outputs
            .get(&instance)
            .is_some_and(|output| output.aside(self.config.quick_retries))
    }

    pub fn outputs(&self) -> &BTreeMap<InstanceId, Output> {
        &self.outputs
    }

    pub fn in_flight(&self) -> Option<&InFlight> {
        self.in_flight.as_ref()
    }

    pub fn needs_reset(&self) -> bool {
        self.reset.is_some()
    }

    pub fn resetting(&self) -> Option<Resetting> {
        self.reset.and_then(|r| r.in_flight)
    }

    pub fn observed(&self) -> Option<&Snapshot> {
        self.observed.as_ref()
    }

    pub fn broken(&self) -> Option<String> {
        let closed = self.gated() || self.reset.is_some();
        let busy = self.in_flight.map(|flight| flight.instance);
        if closed && let Some(flight) = self.in_flight {
            return Some(format!(
                "{:?} is in flight while paused, asleep or before the reset",
                flight.command
            ));
        }
        if self.gated() && (self.scan.is_some() || self.resetting().is_some()) {
            return Some("something is asked of the display while paused or asleep".to_string());
        }
        if let Some(instance) = busy
            && !self.outputs.contains_key(&instance)
        {
            return Some(format!(
                "a change is in flight for {instance:?}, which is gone"
            ));
        }
        for (id, output) in &self.outputs {
            let fits = match output.phase {
                Phase::Discovered => !self.gated() && output.hold == Hold::Nothing,
                Phase::Initializing => output.hold == Hold::Nothing && busy == Some(*id),
                Phase::Active => !closed && matches!(output.hold, Hold::Lit { .. }),
                Phase::Recovering => !closed && matches!(output.hold, Hold::Unknown { .. }),
                Phase::Suspended => closed,
                Phase::Retiring => output.hold != Hold::Nothing || busy == Some(*id),
            };
            if !fits {
                return Some(format!(
                    "{id:?} is {:?} holding {:?}",
                    output.phase, output.hold
                ));
            }
            let shown = matches!(
                output.phase,
                Phase::Initializing | Phase::Active | Phase::Recovering
            );
            if self.standby && shown {
                return Some(format!(
                    "{id:?} is {:?} although the screens are asked off",
                    output.phase
                ));
            }
            for (other, later) in self.outputs.range(id..).skip(1) {
                if output.wanted() && later.wanted() && output.connector == later.connector {
                    return Some(format!(
                        "{id:?} and {other:?} are both live on {:?}",
                        output.connector
                    ));
                }
                if let Some(crtc) = output.hold.crtc()
                    && later.hold.crtc() == Some(crtc)
                {
                    return Some(format!("{id:?} and {other:?} both hold {crtc:?}"));
                }
            }
        }
        None
    }

    pub fn handle(&mut self, event: Event, now: Time) {
        match event {
            Event::Hotplug => self.stale = true,
            Event::Scanned { scan, snapshot } => self.scanned(scan, snapshot, now),
            Event::Completed {
                command,
                instance,
                outcome,
            } => self.completed(command, instance, outcome, now),
            Event::Reset { command, outcome } => self.reset_done(command, outcome, now),
            Event::Stalled { crtc } => self.stalled(crtc, now),
            Event::Retry => self.retry(now),
            Event::Paused => {
                self.suspend();
                self.paused = true;
            }
            Event::Resumed => {
                self.suspend();
                self.paused = false;
                self.start_over(now);
            }
            Event::Sleeping => {
                self.suspend();
                self.asleep = true;
            }
            Event::Woke => {
                self.suspend();
                self.asleep = false;
                self.start_over(now);
            }
            Event::CardReplaced => {
                self.suspend();
                self.outputs.clear();
                self.start_over(now);
            }
            Event::Broken => self.broke(now),
            Event::Standby => {
                if !self.standby {
                    self.standby = true;
                    if self.reset.is_none() {
                        self.suspend();
                        self.start_over(now);
                    }
                }
            }
            Event::Roused => self.standby = false,
        }
    }

    pub fn reconcile(&mut self, now: Time) -> Vec<Command> {
        let mut commands = Vec::new();
        if self.gated() {
            return commands;
        }
        self.expire(now);
        if now >= self.next_rescan {
            self.stale = true;
            self.next_rescan = now.after(self.config.rescan_every);
        }
        if self.stale && self.scan.is_none() && now >= self.scan_after {
            let scan = ScanId(self.fresh());
            self.scan = Some(PendingScan { scan, sent_at: now });
            self.stale = false;
            commands.push(Command::Scan { scan });
        }
        if self.in_flight.is_some() || self.resetting().is_some() {
            return commands;
        }
        if let Some(reset) = self.reset {
            if reset.retry_at <= now {
                let command = CommandId(self.fresh());
                self.reset = Some(DisplayReset {
                    in_flight: Some(Resetting {
                        command,
                        sent_at: now,
                    }),
                    ..reset
                });
                commands.push(Command::Reset { command });
            }
            return commands;
        }
        if self.room.is_some_and(|room| !self.stands(room)) {
            self.end_room();
        }
        self.wait_for_calm();
        self.start_asking();
        if let Some((instance, action)) = self.next_step(now)
            && let Some(command) = self.send(instance, action, now)
        {
            commands.push(command);
        }
        commands
    }

    pub fn wake_at(&self, now: Time) -> Option<Time> {
        if self.gated() {
            return None;
        }
        let scan = self.scan.map(|p| p.sent_at.after(self.config.scan_timeout));
        let flight = self
            .in_flight
            .map(|f| f.sent_at.after(self.config.command_timeout));
        let retries = self.outputs.values().map(|o| o.retry_at);
        let reset = self.reset.map(|r| match r.in_flight {
            Some(f) => f.sent_at.after(self.config.command_timeout),
            None => r.retry_at,
        });
        let soonest = scan
            .into_iter()
            .chain(flight)
            .chain(reset)
            .chain(retries)
            .filter(|t| *t > now)
            .min();
        Some(soonest.map_or(self.next_rescan, |t| t.min(self.next_rescan)))
    }

    pub fn published(&self) -> Vec<Published> {
        let mut lit: Vec<Published> = self
            .outputs
            .iter()
            .filter_map(|(id, o)| match (o.phase, o.hold) {
                (Phase::Active, Hold::Lit { crtc, mode }) => Some(Published {
                    instance: *id,
                    connector: o.connector,
                    monitor: o.monitor,
                    crtc,
                    mode,
                    x: 0,
                }),
                _ => None,
            })
            .collect();
        lit.sort_by_key(|p| p.connector);
        let mut x = 0u32;
        for p in &mut lit {
            p.x = x;
            x = x.saturating_add(p.mode.width);
        }
        lit
    }

    fn fresh(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    fn scanned(&mut self, scan: ScanId, snapshot: Snapshot, now: Time) {
        if !self.awaits(scan) {
            return;
        }
        self.scan = None;
        for output in self.outputs.values_mut() {
            if !output.wanted() {
                continue;
            }
            let still_there = snapshot
                .connectors
                .iter()
                .find(|r| r.id == output.connector)
                .and_then(|r| r.monitor.as_ref())
                .is_some_and(|m| m.id == output.monitor);
            if !still_there {
                output.phase = Phase::Retiring;
            }
        }
        for report in &snapshot.connectors {
            let Some(monitor) = &report.monitor else {
                continue;
            };
            let live = self
                .outputs
                .values_mut()
                .find(|o| o.wanted() && o.connector == report.id);
            match live {
                Some(output) => {
                    if output.modes != monitor.modes {
                        output.modes.clone_from(&monitor.modes);
                        output.rungs = ladder(&monitor.modes);
                    }
                    output.saw_link(scan, report.link, self.config, now);
                }
                None => {
                    let instance = InstanceId(self.fresh());
                    self.outputs.insert(
                        instance,
                        Output {
                            connector: report.id,
                            monitor: monitor.id,
                            modes: monitor.modes.clone(),
                            phase: Phase::Discovered,
                            hold: Hold::Nothing,
                            failures: 0,
                            retry_at: Time(0),
                            served: 0,
                            link: report.link,
                            relit: None,
                            link_failures: 0,
                            stalls: 0,
                            lit_at: Time(0),
                            rungs: ladder(&monitor.modes),
                            down: 0,
                            sought: false,
                        },
                    );
                }
            }
        }
        if self.observed.as_ref() != Some(&snapshot) {
            self.room = None;
            for output in self.outputs.values_mut() {
                output.afresh();
            }
            self.overtaken = true;
        }
        self.observed = Some(snapshot);
        self.tidy();
    }

    fn completed(&mut self, command: CommandId, instance: InstanceId, outcome: Outcome, now: Time) {
        let Some(flight) = self
            .in_flight
            .take_if(|f| f.command == command && f.instance == instance)
        else {
            return;
        };
        let config = self.config;
        let next = self.next_id;
        let overtaken = self.overtaken;
        let giving = self
            .room
            .filter(|room| room.stage == Stage::Giving && room.giver == instance);
        let mut freed = false;
        let mut raised = false;
        let mut lit_anew = false;
        let mut dark_at_every_rung = false;
        if let Some(output) = self.outputs.get_mut(&instance) {
            match (flight.action, outcome) {
                (Action::Test { .. }, _) => {}
                (Action::Enable { crtc, mode }, Outcome::Done) => {
                    freed = matches!(output.hold, Hold::Lit { mode: was, .. } if was != mode);
                    raised = matches!(output.hold, Hold::Lit { mode: was, .. } if output.above(mode, was));
                    lit_anew = !matches!(output.hold, Hold::Lit { .. });
                    let in_place = output.hold == Hold::Lit { crtc, mode };
                    output.forget_old_stalls(config, now);
                    output.hold = Hold::Lit { crtc, mode };
                    output.failures = 0;
                    output.sought = false;
                    if !in_place {
                        output.lit_at = now;
                    }
                    if output.link == Link::Bad {
                        output.relit = Some(next);
                        output.link = Link::Good;
                    }
                    if let Some(room) = giving {
                        output.down = room.rung;
                    }
                }
                (Action::Disable { .. }, Outcome::Done) => {
                    freed = true;
                    output.hold = Hold::Nothing;
                }
                (Action::Enable { .. }, Outcome::Refused) if giving.is_some() => {}
                (Action::Enable { .. }, Outcome::Refused) => {
                    if !overtaken {
                        dark_at_every_rung =
                            output.refused(config, now) && output.hold == Hold::Nothing;
                    }
                }
                (_, Outcome::Failed | Outcome::Refused) => {
                    output.forget_old_stalls(config, now);
                    output.failures = output.failures.saturating_add(1);
                    if output.link == Link::Bad {
                        output.link_failures = output.link_failures.saturating_add(1);
                    }
                    let count = output.failures.max(output.link_failures);
                    let count = count.max(output.stalls);
                    output.retry_at = now.after(backoff(config, count));
                }
            }
            output.settle();
        }
        if freed {
            let made_for = giving.map(|room| room.wanted_by);
            for (id, other) in &mut self.outputs {
                if made_for.is_some_and(|wanting| wanting != *id) {
                    continue;
                }
                let every_screen_was_asked = other.sought && raised;
                if *id != instance {
                    other.afresh();
                }
                other.sought = every_screen_was_asked;
            }
        }
        if matches!(flight.action, Action::Test { .. }) {
            self.tested(instance, outcome, now);
        } else if let Some(room) = giving {
            self.gave(room, outcome, now);
        } else if dark_at_every_rung {
            self.look_for_room(instance);
        } else if freed || lit_anew {
            self.end_room();
        }
        self.tidy();
    }

    fn look_for_room(&mut self, instance: InstanceId) {
        if let Some(room) = self.room {
            if room.stage == Stage::Given && room.wanted_by == instance {
                self.end_room();
                if let Some(output) = self.outputs.get_mut(&instance) {
                    output.sought = true;
                }
            }
            return;
        }
        let dark = self
            .outputs
            .get(&instance)
            .is_some_and(|output| !output.sought);
        if dark {
            self.room = Some(Room {
                wanted_by: instance,
                giver: instance,
                rung: 0,
                stage: Stage::Waiting,
            });
            self.start_asking();
        }
    }

    fn start_asking(&mut self) {
        let Some(room) = self.room.filter(|room| room.stage == Stage::Waiting) else {
            return;
        };
        if !self.others_are_calm(room.wanted_by) {
            return;
        }
        match self.giver_below(room.wanted_by, None) {
            Some((giver, rung)) => {
                self.room = Some(Room {
                    giver,
                    rung,
                    stage: Stage::Asking,
                    ..room
                });
            }
            None => {
                self.room = None;
                if let Some(output) = self.outputs.get_mut(&room.wanted_by) {
                    output.sought = true;
                }
            }
        }
    }

    fn wait_for_calm(&mut self) {
        if let Some(room) = self.room
            && room.stage == Stage::Asking
            && !self.others_are_calm(room.wanted_by)
        {
            self.room = Some(Room {
                giver: room.wanted_by,
                rung: 0,
                stage: Stage::Waiting,
                ..room
            });
        }
    }

    fn tested(&mut self, instance: InstanceId, outcome: Outcome, now: Time) {
        let Some(room) = self
            .room
            .filter(|room| room.stage == Stage::Asking && room.wanted_by == instance)
        else {
            return;
        };
        match outcome {
            Outcome::Done => {
                self.room = Some(Room {
                    stage: Stage::Giving,
                    ..room
                });
            }
            Outcome::Refused => {
                let lower = room.rung.saturating_add(1);
                let further = self
                    .outputs
                    .get(&room.giver)
                    .is_some_and(|giver| lower < giver.rungs.len());
                let next = if further {
                    Some((room.giver, lower))
                } else {
                    self.giver_below(instance, Some(room.giver))
                };
                match next {
                    Some((giver, rung)) => {
                        self.room = Some(Room {
                            giver,
                            rung,
                            ..room
                        });
                    }
                    None => self.no_room(instance, true, now),
                }
            }
            Outcome::Failed => self.no_room(instance, false, now),
        }
    }

    fn gave(&mut self, room: Room, outcome: Outcome, now: Time) {
        if outcome == Outcome::Done {
            self.room = Some(Room {
                stage: Stage::Given,
                ..room
            });
            if let Some(wanting) = self.outputs.get_mut(&room.wanted_by) {
                wanting.retry_at = now;
            }
        } else {
            self.no_room(room.wanted_by, false, now);
        }
    }

    fn no_room(&mut self, instance: InstanceId, every_screen_was_asked: bool, now: Time) {
        self.room = None;
        let wait = self.config.rescan_every;
        if let Some(output) = self.outputs.get_mut(&instance) {
            output.retry_at = now.after(wait);
            output.sought = every_screen_was_asked;
        }
    }

    fn end_room(&mut self) {
        if let Some(room) = self.room.take() {
            for (id, other) in &mut self.outputs {
                if *id != room.wanted_by {
                    other.afresh();
                }
            }
        }
    }

    fn others_are_calm(&self, instance: InstanceId) -> bool {
        self.outputs
            .iter()
            .all(|(id, other)| *id == instance || other.hold == Hold::Nothing || other.calm())
    }

    fn giver_below(
        &self,
        instance: InstanceId,
        below: Option<InstanceId>,
    ) -> Option<(InstanceId, usize)> {
        let upto = below.map_or(Bound::Unbounded, Bound::Excluded);
        self.outputs
            .range((Bound::Unbounded, upto))
            .rev()
            .filter(|(id, other)| **id != instance && other.calm())
            .find_map(|(id, other)| {
                let rung = other.down.saturating_add(1);
                (rung < other.rungs.len()).then_some((*id, rung))
            })
    }

    fn spare(&self, instance: InstanceId) -> Option<CrtcId> {
        let output = self.outputs.get(&instance)?;
        if self.connector_taken(output.connector, instance) {
            return None;
        }
        let snapshot = self.observed.as_ref()?;
        let report = snapshot
            .connectors
            .iter()
            .find(|report| report.id == output.connector)?;
        report.crtcs.iter().copied().find(|crtc| {
            snapshot.crtcs.contains(crtc)
                && !self
                    .outputs
                    .values()
                    .any(|other| other.hold.crtc() == Some(*crtc))
        })
    }

    fn stands(&self, room: Room) -> bool {
        let Some(wanting) = self.outputs.get(&room.wanted_by) else {
            return false;
        };
        let tried = !wanting.aside(self.config.quick_retries);
        let asked = self.outputs.get(&room.giver).is_some_and(Output::calm);
        match room.stage {
            Stage::Waiting | Stage::Given => tried,
            Stage::Asking | Stage::Giving => tried && asked,
        }
    }

    fn room_step(&self, now: Time) -> Option<(u64, InstanceId, Action)> {
        let room = self.room.filter(|room| room.stage != Stage::Waiting)?;
        let giver = self.outputs.get(&room.giver)?;
        let lower = giver.rungs.get(room.rung).copied()?;
        match room.stage {
            Stage::Asking => {
                let wanting = self.outputs.get(&room.wanted_by)?;
                let action = Action::Test {
                    crtc: self.spare(room.wanted_by)?,
                    mode: wanting.rungs.last().copied()?,
                    giver: room.giver,
                    lower,
                };
                Some((wanting.served, room.wanted_by, action))
            }
            Stage::Giving if giver.retry_at <= now => {
                let crtc = giver.hold.crtc()?;
                let action = Action::Enable { crtc, mode: lower };
                Some((giver.served, room.giver, action))
            }
            Stage::Waiting | Stage::Giving | Stage::Given => None,
        }
    }

    fn stalled(&mut self, crtc: CrtcId, now: Time) {
        if self.gated() {
            return;
        }
        let config = self.config;
        let busy = self.in_flight.map(|flight| flight.instance);
        let Some((_, output)) = self.outputs.iter_mut().find(|(id, output)| {
            Some(**id) != busy
                && output.phase == Phase::Active
                && output.hold.crtc() == Some(crtc)
                && matches!(output.hold, Hold::Lit { .. })
        }) else {
            return;
        };
        output.stalls = if now < output.lit_at.after(config.rescan_every) {
            output.stalls.saturating_add(1)
        } else {
            1
        };
        output.hold = Hold::Unknown { crtc };
        let most = output.failures.max(output.link_failures).max(output.stalls);
        output.retry_at = output.retry_at.max(now.after(backoff(config, most)));
        output.settle();
    }

    fn retry(&mut self, now: Time) {
        let quick = self.config.quick_retries;
        for output in self.outputs.values_mut() {
            if output.aside(quick) {
                output.failures = 0;
                output.link_failures = 0;
                output.stalls = 0;
                output.retry_at = now;
            }
        }
    }

    fn suspend(&mut self) {
        self.in_flight = None;
        self.scan = None;
        if let Some(reset) = &mut self.reset {
            reset.in_flight = None;
        }
        for output in self.outputs.values_mut() {
            if output.wanted() {
                output.phase = Phase::Suspended;
            }
        }
        self.tidy();
    }

    fn start_over(&mut self, now: Time) {
        self.scan_after = now;
        self.stale = true;
        self.observed = None;
        self.reset = Some(DisplayReset {
            in_flight: None,
            failures: 0,
            retry_at: now,
        });
    }

    fn broke(&mut self, now: Time) {
        let config = self.config;
        let again = self
            .whole_since
            .is_none_or(|since| now < since.after(config.rescan_every));
        self.breaks = if again {
            self.breaks.saturating_add(1)
        } else {
            1
        };
        self.whole_since = None;
        let waiting = self.reset.filter(|reset| reset.in_flight.is_none());
        let wait = match self.breaks {
            0 | 1 => 0,
            more => backoff(config, more - 1),
        };
        self.suspend();
        self.outputs.clear();
        self.start_over(now);
        let reset = waiting.unwrap_or(DisplayReset {
            in_flight: None,
            failures: 0,
            retry_at: now.after(wait),
        });
        self.scan_after = reset.retry_at;
        self.reset = Some(reset);
    }

    fn reset_done(&mut self, command: CommandId, outcome: Outcome, now: Time) {
        let config = self.config;
        let Some(reset) = &mut self.reset else {
            return;
        };
        if reset.in_flight.map(|f| f.command) != Some(command) {
            return;
        }
        reset.in_flight = None;
        if outcome != Outcome::Done {
            reset.failures = reset.failures.saturating_add(1);
            reset.retry_at = now.after(backoff(config, reset.failures));
            return;
        }
        self.reset = None;
        self.whole_since = Some(now);
        self.outputs.retain(|_, o| o.wanted());
        for output in self.outputs.values_mut() {
            output.hold = Hold::Nothing;
            output.phase = Phase::Discovered;
            output.link_failures = 0;
            output.stalls = 0;
            output.failures = 0;
            output.retry_at = now;
            output.sought = false;
        }
    }

    fn expire(&mut self, now: Time) {
        let config = self.config;
        if self
            .scan
            .is_some_and(|p| now >= p.sent_at.after(config.scan_timeout))
        {
            self.scan = None;
            self.stale = true;
        }
        let late = self
            .in_flight
            .take_if(|f| now >= f.sent_at.after(config.command_timeout));
        if let Some(flight) = late
            && matches!(flight.action, Action::Test { .. })
        {
            if let Some(output) = self.outputs.get_mut(&flight.instance) {
                output.settle();
            }
            self.no_room(flight.instance, false, now);
            self.tidy();
        } else if let Some(flight) = late
            && let Some(output) = self.outputs.get_mut(&flight.instance)
        {
            output.forget_old_stalls(config, now);
            output.hold = Hold::Unknown {
                crtc: flight.action.crtc(),
            };
            output.failures = output.failures.saturating_add(1);
            let tries = output.failures.max(output.link_failures).max(output.stalls);
            output.retry_at = now.after(backoff(config, tries));
            output.settle();
        }
        if let Some(reset) = &mut self.reset
            && reset
                .in_flight
                .is_some_and(|f| now >= f.sent_at.after(config.command_timeout))
        {
            reset.in_flight = None;
            reset.failures = reset.failures.saturating_add(1);
            reset.retry_at = now.after(backoff(config, reset.failures));
        }
    }

    fn next_step(&self, now: Time) -> Option<(InstanceId, Action)> {
        let plan = self.plan(now);
        self.outputs
            .iter()
            .filter(|(_, o)| o.retry_at <= now)
            .filter_map(|(id, o)| {
                let action = match (o.phase, o.hold) {
                    (Phase::Retiring | Phase::Recovering, hold) => {
                        Action::Disable { crtc: hold.crtc()? }
                    }
                    (Phase::Active, Hold::Lit { crtc, mode }) => {
                        let wanted = o.aim()?;
                        if wanted != mode {
                            Action::Enable { crtc, mode: wanted }
                        } else if o.link == Link::Bad {
                            Action::Enable { crtc, mode }
                        } else {
                            return None;
                        }
                    }
                    (Phase::Discovered, Hold::Nothing) if !self.standby => Action::Enable {
                        crtc: *plan.get(id)?,
                        mode: o.aim()?,
                    },
                    _ => return None,
                };
                Some((o.served, *id, action))
            })
            .chain(self.room_step(now))
            .min_by_key(|(served, id, _)| (*served, *id))
            .map(|(_, id, action)| (id, action))
    }

    fn plan(&self, now: Time) -> BTreeMap<InstanceId, CrtcId> {
        let Some(snapshot) = self.observed.as_ref() else {
            return BTreeMap::new();
        };
        let held: BTreeSet<CrtcId> = self
            .outputs
            .values()
            .filter_map(|o| o.hold.crtc())
            .collect();
        let mut waiting: Vec<(&InstanceId, &Output)> = self
            .outputs
            .iter()
            .filter(|(id, o)| {
                o.phase == Phase::Discovered
                    && o.aim().is_some()
                    && !self.connector_taken(o.connector, **id)
            })
            .collect();
        waiting.sort_by_key(|(id, o)| (o.retry_at > now, o.served, **id));
        let waiting: Vec<(InstanceId, Vec<CrtcId>)> = waiting
            .into_iter()
            .map(|(id, o)| {
                let usable = snapshot
                    .connectors
                    .iter()
                    .find(|r| r.id == o.connector)
                    .map(|r| {
                        r.crtcs
                            .iter()
                            .copied()
                            .filter(|c| snapshot.crtcs.contains(c) && !held.contains(c))
                            .collect()
                    })
                    .unwrap_or_default();
                (*id, usable)
            })
            .collect();
        matching(&waiting)
    }

    fn connector_taken(&self, connector: ConnectorId, except: InstanceId) -> bool {
        self.outputs
            .iter()
            .any(|(id, o)| *id != except && o.connector == connector && o.hold != Hold::Nothing)
    }

    fn send(&mut self, instance: InstanceId, action: Action, now: Time) -> Option<Command> {
        let lowered = match action {
            Action::Test { giver, lower, .. } => {
                let giver = self.outputs.get(&giver)?;
                Some(Drive {
                    connector: giver.connector,
                    crtc: giver.hold.crtc()?,
                    mode: lower,
                })
            }
            Action::Enable { .. } | Action::Disable { .. } => None,
        };
        let command = CommandId(self.fresh());
        let output = self.outputs.get_mut(&instance)?;
        output.served = command.0;
        if output.phase == Phase::Discovered {
            output.phase = Phase::Initializing;
        }
        self.in_flight = Some(InFlight {
            command,
            instance,
            action,
            sent_at: now,
        });
        self.overtaken = false;
        let connector = output.connector;
        Some(match action {
            Action::Enable { crtc, mode } => Command::Enable {
                command,
                instance,
                connector,
                crtc,
                mode,
            },
            Action::Disable { crtc } => Command::Disable {
                command,
                instance,
                connector,
                crtc,
            },
            Action::Test { crtc, mode, .. } => Command::Test {
                command,
                instance,
                new: Drive {
                    connector,
                    crtc,
                    mode,
                },
                lowered: lowered?,
            },
        })
    }

    fn tidy(&mut self) {
        let busy = self.in_flight.map(|f| f.instance);
        self.outputs
            .retain(|id, o| o.wanted() || o.hold != Hold::Nothing || Some(*id) == busy);
    }
}

fn matching(waiting: &[(InstanceId, Vec<CrtcId>)]) -> BTreeMap<InstanceId, CrtcId> {
    let mut assigned = BTreeMap::new();
    for (id, _) in waiting {
        augment(*id, waiting, &mut assigned, &mut BTreeSet::new());
    }
    assigned.into_iter().map(|(crtc, id)| (id, crtc)).collect()
}

fn augment(
    id: InstanceId,
    waiting: &[(InstanceId, Vec<CrtcId>)],
    assigned: &mut BTreeMap<CrtcId, InstanceId>,
    seen: &mut BTreeSet<CrtcId>,
) -> bool {
    let Some((_, usable)) = waiting.iter().find(|(i, _)| *i == id) else {
        return false;
    };
    for crtc in usable {
        if !seen.insert(*crtc) {
            continue;
        }
        let free = match assigned.get(crtc).copied() {
            None => true,
            Some(other) => augment(other, waiting, assigned, seen),
        };
        if free {
            assigned.insert(*crtc, id);
            return true;
        }
    }
    false
}

pub fn ladder(modes: &[Mode]) -> Vec<Mode> {
    let Some(top) = modes.first().copied() else {
        return Vec::new();
    };
    let mut rungs: Vec<Mode> = Vec::new();
    for mode in modes {
        let larger = mode.width > top.width || mode.height > top.height;
        let faster = (mode.width, mode.height) == (top.width, top.height)
            && mode.refresh_mhz > top.refresh_mhz;
        if !larger && !faster && !rungs.contains(mode) {
            rungs.push(*mode);
        }
    }
    rungs.sort_by_key(|mode| {
        let pixels = u64::from(mode.width).saturating_mul(u64::from(mode.height));
        Reverse((pixels, mode.width, mode.refresh_mhz))
    });
    rungs
}

fn backoff(config: Config, failures: u32) -> u64 {
    if failures == 0 || failures > config.quick_retries {
        return config.rescan_every;
    }
    let factor = 1u64.checked_shl(failures - 1).unwrap_or(u64::MAX);
    config
        .first_backoff
        .saturating_mul(factor)
        .min(config.rescan_every)
}

#[cfg(test)]
mod tests {
    use super::{Config, Hold, Model, Phase, backoff, ladder, matching};
    use crate::contract::{
        Command, ConnectorId, ConnectorReport, CrtcId, Event, InstanceId, Link, Mode, MonitorId,
        MonitorReport, Outcome, Snapshot, Time,
    };

    fn at(width: u32, height: u32, hz: u32) -> Mode {
        Mode {
            width,
            height,
            refresh_mhz: hz * 1_000,
        }
    }

    #[test]
    fn the_ladder_starts_at_the_first_mode_and_lowers_the_refresh_rate_before_the_picture() {
        let modes = [
            at(2560, 1440, 60),
            at(1920, 1080, 60),
            at(2560, 1440, 30),
            at(1280, 720, 60),
            at(1920, 1080, 30),
            at(2560, 1440, 50),
        ];
        assert_eq!(
            ladder(&modes),
            [
                at(2560, 1440, 60),
                at(2560, 1440, 50),
                at(2560, 1440, 30),
                at(1920, 1080, 60),
                at(1920, 1080, 30),
                at(1280, 720, 60),
            ]
        );
    }

    #[test]
    fn no_rung_is_a_bigger_picture_than_the_first_mode_or_a_faster_one_of_its_size() {
        let modes = [
            at(2560, 1440, 60),
            at(3840, 2160, 30),
            at(2560, 1440, 144),
            at(3440, 1080, 60),
            at(1080, 1920, 60),
            at(1920, 1080, 144),
        ];
        assert_eq!(ladder(&modes), [at(2560, 1440, 60), at(1920, 1080, 144)]);
    }

    #[test]
    fn a_smaller_picture_may_be_faster_than_the_first_mode() {
        let modes = [at(3840, 2160, 30), at(1920, 1080, 60), at(1920, 1080, 30)];
        assert_eq!(
            ladder(&modes),
            [at(3840, 2160, 30), at(1920, 1080, 60), at(1920, 1080, 30)]
        );
    }

    #[test]
    fn a_mode_listed_twice_is_one_rung_and_no_modes_make_no_ladder() {
        let modes = [at(1920, 1080, 60), at(1280, 720, 60), at(1920, 1080, 60)];
        assert_eq!(ladder(&modes), [at(1920, 1080, 60), at(1280, 720, 60)]);
        assert!(ladder(&[]).is_empty());
    }

    #[test]
    fn a_long_list_loses_no_mode() {
        let modes: Vec<Mode> = (0..200).map(|n| at(4000 - 10 * n, 2000, 60)).collect();
        assert_eq!(ladder(&modes), modes);
    }

    #[test]
    fn backoff_doubles_then_falls_back_to_the_rescan_interval() {
        let config = Config::default();
        let waits: Vec<u64> = (1..=6).map(|n| backoff(config, n)).collect();
        assert_eq!(waits, [100, 200, 400, 800, 5_000, 5_000]);
    }

    #[test]
    fn backoff_never_exceeds_the_rescan_interval() {
        let config = Config {
            rescan_every: 250,
            first_backoff: 100,
            quick_retries: 80,
            ..Config::default()
        };
        let waits: Vec<u64> = [1, 2, 3, 70].map(|n| backoff(config, n)).to_vec();
        assert_eq!(waits, [100, 200, 250, 250]);
    }

    #[test]
    fn matching_moves_an_earlier_choice_to_fit_everyone() {
        let waiting = vec![
            (InstanceId(1), vec![CrtcId(0), CrtcId(1)]),
            (InstanceId(2), vec![CrtcId(0)]),
        ];
        let plan = matching(&waiting);
        assert_eq!(plan.get(&InstanceId(1)), Some(&CrtcId(1)));
        assert_eq!(plan.get(&InstanceId(2)), Some(&CrtcId(0)));
    }

    #[test]
    fn matching_favours_whoever_comes_first_in_the_list() {
        let waiting = vec![
            (InstanceId(2), vec![CrtcId(0)]),
            (InstanceId(1), vec![CrtcId(0)]),
        ];
        let plan = matching(&waiting);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan.get(&InstanceId(2)), Some(&CrtcId(0)));
    }

    #[test]
    fn matching_leaves_out_whoever_cannot_fit() {
        let waiting = vec![
            (InstanceId(1), vec![CrtcId(0)]),
            (InstanceId(2), vec![CrtcId(0)]),
            (InstanceId(3), vec![]),
        ];
        let plan = matching(&waiting);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan.get(&InstanceId(1)), Some(&CrtcId(0)));
    }

    fn two_plugged() -> Snapshot {
        let port = |id: u32| ConnectorReport {
            id: ConnectorId(id),
            crtcs: vec![CrtcId(1), CrtcId(2)],
            monitor: Some(MonitorReport {
                id: MonitorId(id),
                modes: vec![at(1920, 1080, 60)],
            }),
            link: Link::Good,
        };
        Snapshot {
            crtcs: vec![CrtcId(1), CrtcId(2)],
            connectors: vec![port(1), port(2)],
        }
    }

    fn obeyed(model: &mut Model, now: Time) -> usize {
        answered(model, now).len()
    }

    fn answered(model: &mut Model, now: Time) -> Vec<Command> {
        let commands = model.reconcile(now);
        assert_eq!(model.broken(), None);
        for command in &commands {
            let event = match *command {
                Command::Scan { scan } => Event::Scanned {
                    scan,
                    snapshot: two_plugged(),
                },
                Command::Reset { command } => Event::Reset {
                    command,
                    outcome: Outcome::Done,
                },
                Command::Enable {
                    command, instance, ..
                }
                | Command::Disable {
                    command, instance, ..
                }
                | Command::Test {
                    command, instance, ..
                } => Event::Completed {
                    command,
                    instance,
                    outcome: Outcome::Done,
                },
            };
            model.handle(event, now);
            assert_eq!(model.broken(), None);
        }
        commands
    }

    fn all_answered(model: &mut Model, now: Time) -> Vec<Command> {
        let mut sent = Vec::new();
        loop {
            let commands = answered(model, now);
            if commands.is_empty() {
                return sent;
            }
            sent.extend(commands);
        }
    }

    fn resets(sent: &[Command]) -> usize {
        sent.iter()
            .filter(|command| matches!(command, Command::Reset { .. }))
            .count()
    }

    fn lightings(sent: &[Command]) -> usize {
        sent.iter()
            .filter(|command| matches!(command, Command::Enable { .. }))
            .count()
    }

    #[test]
    fn screens_switched_off_on_request_are_reset_and_stay_dark_until_they_are_asked_on() {
        let (mut model, _) = two_lit();
        model.handle(Event::Standby, Time(10));
        assert_eq!(model.broken(), None);
        assert!(model.standby());
        assert!(model.published().is_empty());
        let sent = all_answered(&mut model, Time(10));
        assert_eq!((resets(&sent), lightings(&sent)), (1, 0));
        assert!(model.published().is_empty());
        assert_eq!(model.outputs().len(), 2);
        assert!(
            all_answered(&mut model, Time(60_000))
                .iter()
                .all(|command| { matches!(command, Command::Scan { .. }) })
        );
        assert!(model.published().is_empty());

        model.handle(Event::Roused, Time(60_000));
        assert!(!model.standby());
        let sent = all_answered(&mut model, Time(60_000));
        assert_eq!((resets(&sent), lightings(&sent)), (0, 2));
        assert_eq!(model.published().len(), 2);
    }

    #[test]
    fn asking_twice_for_screens_off_or_for_screens_on_changes_nothing_the_second_time() {
        let (mut model, _) = two_lit();
        let lit = model.clone();
        model.handle(Event::Roused, Time(10));
        assert_eq!(model, lit);

        model.handle(Event::Standby, Time(10));
        all_answered(&mut model, Time(10));
        let dark = model.clone();
        model.handle(Event::Standby, Time(20));
        assert_eq!(model, dark);
    }

    #[test]
    fn screens_switched_off_on_request_stay_dark_through_everything_that_starts_the_display_over() {
        for events in [
            vec![Event::Paused, Event::Resumed],
            vec![Event::Sleeping, Event::Woke],
            vec![Event::CardReplaced],
            vec![Event::Broken],
        ] {
            let (mut model, _) = two_lit();
            model.handle(Event::Standby, Time(10));
            all_answered(&mut model, Time(10));
            for event in events.clone() {
                model.handle(event, Time(20));
                assert_eq!(model.broken(), None);
            }
            let sent = all_answered(&mut model, Time(20));
            assert_eq!((resets(&sent), lightings(&sent)), (1, 0), "{events:?}");
            assert!(model.published().is_empty(), "{events:?}");
            assert!(model.standby(), "{events:?}");
            model.handle(Event::Roused, Time(30));
            all_answered(&mut model, Time(30));
            assert_eq!(model.published().len(), 2, "{events:?}");
        }
    }

    #[test]
    fn screens_asked_off_while_switched_away_are_reset_on_the_way_back_and_stay_dark() {
        let (mut model, _) = two_lit();
        model.handle(Event::Paused, Time(10));
        model.handle(Event::Standby, Time(11));
        assert_eq!(model.broken(), None);
        assert!(all_answered(&mut model, Time(12)).is_empty());
        model.handle(Event::Resumed, Time(20));
        let sent = all_answered(&mut model, Time(20));
        assert_eq!((resets(&sent), lightings(&sent)), (1, 0));
        assert!(model.published().is_empty());
    }

    #[test]
    fn a_screen_that_counts_as_lit_or_is_being_lit_while_the_screens_are_asked_off_is_found() {
        let (mut model, _) = two_lit();
        model.standby = true;
        assert!(model.broken().is_some());

        let (mut model, ids) = two_lit();
        model.handle(Event::Standby, Time(10));
        all_answered(&mut model, Time(10));
        assert_eq!(model.broken(), None);
        output(&mut model, ids[0]).phase = Phase::Recovering;
        output(&mut model, ids[0]).hold = Hold::Unknown { crtc: CrtcId(1) };
        assert!(model.broken().is_some());
    }

    fn two_lit() -> (Model, Vec<InstanceId>) {
        let mut model = Model::new(Config::default(), Time(0));
        assert_eq!(model.broken(), None);
        while obeyed(&mut model, Time(0)) > 0 {}
        assert_eq!(model.published().len(), 2);
        let ids = model.outputs.keys().copied().collect();
        (model, ids)
    }

    fn output(model: &mut Model, id: InstanceId) -> &mut super::Output {
        model.outputs.get_mut(&id).expect("an output")
    }

    #[test]
    fn a_model_that_went_through_ordinary_steps_finds_nothing_wrong_with_itself() {
        let (mut model, _) = two_lit();
        for event in [Event::Paused, Event::Resumed, Event::Sleeping, Event::Woke] {
            model.handle(event, Time(10));
            assert_eq!(model.broken(), None);
        }
        while obeyed(&mut model, Time(10)) > 0 {}
        assert_eq!(model.published().len(), 2);
    }

    #[test]
    fn two_live_outputs_on_one_connector_are_found() {
        let (mut model, ids) = two_lit();
        output(&mut model, ids[1]).connector = ConnectorId(1);
        let found = model.broken().expect("a finding");
        assert!(found.contains("both live on ConnectorId(1)"), "{found}");
    }

    #[test]
    fn one_crtc_held_by_two_outputs_is_found_whatever_they_are_doing() {
        let (mut model, ids) = two_lit();
        let held = output(&mut model, ids[0]).hold;
        output(&mut model, ids[1]).hold = held;
        let found = model.broken().expect("a finding");
        assert!(found.contains("both hold"), "{found}");

        let (mut model, ids) = two_lit();
        let crtc = output(&mut model, ids[0]).hold.crtc().expect("a CRTC");
        let other = output(&mut model, ids[1]);
        other.phase = Phase::Retiring;
        other.hold = Hold::Unknown { crtc };
        assert!(
            model
                .broken()
                .is_some_and(|found| found.contains("both hold"))
        );
    }

    #[test]
    fn an_output_whose_state_and_hold_disagree_is_found() {
        for (phase, hold) in [
            (Phase::Active, Hold::Nothing),
            (Phase::Active, Hold::Unknown { crtc: CrtcId(2) }),
            (
                Phase::Discovered,
                Hold::Lit {
                    crtc: CrtcId(2),
                    mode: at(1920, 1080, 60),
                },
            ),
            (Phase::Initializing, Hold::Nothing),
            (
                Phase::Recovering,
                Hold::Lit {
                    crtc: CrtcId(2),
                    mode: at(1920, 1080, 60),
                },
            ),
            (Phase::Recovering, Hold::Nothing),
            (Phase::Suspended, Hold::Nothing),
            (Phase::Retiring, Hold::Nothing),
        ] {
            let (mut model, ids) = two_lit();
            let other = if output(&mut model, ids[0]).hold.crtc() == Some(CrtcId(2)) {
                ids[0]
            } else {
                ids[1]
            };
            let changed = output(&mut model, other);
            changed.phase = phase;
            changed.hold = hold;
            let found = model.broken();
            assert!(
                found.as_ref().is_some_and(|text| text.contains("holding")),
                "{phase:?} {hold:?}: {found:?}"
            );
        }
    }

    #[test]
    fn a_screen_that_counts_as_lit_behind_the_gate_or_before_the_reset_is_found() {
        let (mut model, _) = two_lit();
        model.paused = true;
        assert!(model.broken().is_some());

        let (mut model, _) = two_lit();
        model.asleep = true;
        assert!(model.broken().is_some());

        let (mut model, _) = two_lit();
        model.start_over(Time(0));
        assert!(model.broken().is_some());
    }

    #[test]
    fn a_change_in_flight_behind_the_gate_or_for_an_output_that_is_gone_is_found() {
        let mut model = Model::new(Config::default(), Time(0));
        let mut sent = Vec::new();
        while sent.is_empty() {
            let commands = model.reconcile(Time(0));
            for command in commands {
                match command {
                    Command::Scan { scan } => model.handle(
                        Event::Scanned {
                            scan,
                            snapshot: two_plugged(),
                        },
                        Time(0),
                    ),
                    Command::Reset { command } => model.handle(
                        Event::Reset {
                            command,
                            outcome: Outcome::Done,
                        },
                        Time(0),
                    ),
                    Command::Enable { instance, .. }
                    | Command::Disable { instance, .. }
                    | Command::Test { instance, .. } => {
                        sent.push(instance);
                    }
                }
            }
        }
        assert_eq!(model.broken(), None);

        let mut gated = model.clone();
        gated.paused = true;
        let found = gated.broken().expect("a finding");
        assert!(found.contains("in flight while paused"), "{found}");

        let mut resetting = model.clone();
        resetting.start_over(Time(0));
        assert!(resetting.broken().is_some());

        let mut gone = model.clone();
        gone.outputs.remove(&sent[0]);
        let found = gone.broken().expect("a finding");
        assert!(found.contains("which is gone"), "{found}");
    }

    #[test]
    fn a_question_to_the_display_behind_the_gate_is_found() {
        let mut model = Model::new(Config::default(), Time(0));
        let commands = model.reconcile(Time(0));
        assert!(commands.iter().any(|c| matches!(c, Command::Scan { .. })));
        assert!(commands.iter().any(|c| matches!(c, Command::Reset { .. })));
        assert_eq!(model.broken(), None);
        let mut scanning = model.clone();
        scanning.reset = None;
        scanning.asleep = true;
        let found = scanning.broken().expect("a finding");
        assert!(found.contains("asked of the display"), "{found}");
        let mut resetting = model.clone();
        resetting.scan = None;
        resetting.paused = true;
        assert!(resetting.broken().is_some());
    }
}

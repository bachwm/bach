use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bach_model::{
    Command, CommandId, ConnectorId, ConnectorReport, CrtcId, Drive, Event, InstanceId, Link, Mode,
    MonitorId, MonitorReport, Outcome, Snapshot,
};

const REMEMBERED: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Port {
    crtcs: Vec<CrtcId>,
    monitor: Option<MonitorId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Faults {
    drop: u32,
    duplicate: u32,
    fail: u32,
    stall: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Light(Mode),
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stalled {
    command: CommandId,
    instance: InstanceId,
    connector: ConnectorId,
    crtc: CrtcId,
    change: Change,
}

#[derive(Clone, Debug)]
pub struct Fake {
    crtcs: Vec<CrtcId>,
    ports: BTreeMap<ConnectorId, Port>,
    monitors: BTreeMap<MonitorId, Vec<Mode>>,
    driving: BTreeMap<CrtcId, (ConnectorId, Mode)>,
    bad_links: BTreeSet<ConnectorId>,
    queue: VecDeque<Event>,
    delivered: VecDeque<Event>,
    faults: Faults,
    stalled: Vec<Stalled>,
    silent: Vec<ConnectorId>,
    refusing: Vec<ConnectorId>,
    grudging: Vec<ConnectorId>,
    stubborn: Vec<ConnectorId>,
    paused: bool,
    last_notice_paused: bool,
    asleep: bool,
    waking: bool,
    replacing: u32,
    room: Option<u64>,
    violations: Vec<String>,
}

impl Fake {
    pub fn new(
        crtcs: Vec<CrtcId>,
        ports: Vec<(ConnectorId, Vec<CrtcId>)>,
        monitors: Vec<(MonitorId, Vec<Mode>)>,
    ) -> Fake {
        Fake {
            crtcs,
            ports: ports
                .into_iter()
                .map(|(id, crtcs)| {
                    (
                        id,
                        Port {
                            crtcs,
                            monitor: None,
                        },
                    )
                })
                .collect(),
            monitors: monitors.into_iter().collect(),
            driving: BTreeMap::new(),
            bad_links: BTreeSet::new(),
            queue: VecDeque::new(),
            delivered: VecDeque::new(),
            faults: Faults::default(),
            stalled: Vec::new(),
            silent: Vec::new(),
            refusing: Vec::new(),
            grudging: Vec::new(),
            stubborn: Vec::new(),
            paused: false,
            last_notice_paused: false,
            asleep: false,
            waking: false,
            replacing: 0,
            room: None,
            violations: Vec::new(),
        }
    }

    pub fn crtc_count(&self) -> usize {
        self.crtcs.len()
    }

    pub fn connector_count(&self) -> usize {
        self.ports.len()
    }

    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    pub fn pending_events(&self) -> Vec<Event> {
        self.queue.iter().cloned().collect()
    }

    pub fn driving(&self) -> &BTreeMap<CrtcId, (ConnectorId, Mode)> {
        &self.driving
    }

    pub fn plugged(&self) -> BTreeMap<ConnectorId, MonitorId> {
        self.ports
            .iter()
            .filter_map(|(id, port)| port.monitor.map(|m| (*id, m)))
            .collect()
    }

    pub fn possible(&self, connector: ConnectorId) -> Vec<CrtcId> {
        self.ports
            .get(&connector)
            .map(|p| {
                p.crtcs
                    .iter()
                    .copied()
                    .filter(|c| self.crtcs.contains(c))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn preferred(&self, monitor: MonitorId) -> Option<Mode> {
        self.monitors
            .get(&monitor)
            .and_then(|modes| modes.first().copied())
    }

    pub fn modes(&self, monitor: MonitorId) -> &[Mode] {
        self.monitors.get(&monitor).map_or(&[], Vec::as_slice)
    }

    pub fn give_room(&mut self, room: Option<u64>) {
        self.room = room;
    }

    pub fn fits(&self, connector: ConnectorId, mode: Mode) -> bool {
        self.has_room(self.held().into_values(), connector, mode)
    }

    pub fn fits_beside(&self, new: (ConnectorId, Mode), lowered: (ConnectorId, Mode)) -> bool {
        let others = self
            .held()
            .into_values()
            .filter(|(lit, _)| *lit != lowered.0)
            .chain([(lowered.0, load(lowered.1))]);
        self.has_room(others, new.0, new.1)
    }

    fn held(&self) -> BTreeMap<CrtcId, (ConnectorId, u64)> {
        let mut held: BTreeMap<CrtcId, (ConnectorId, u64)> = self
            .driving
            .iter()
            .map(|(crtc, (lit, at))| (*crtc, (*lit, load(*at))))
            .collect();
        for pending in &self.stalled {
            if let Change::Light(coming) = pending.change {
                let now = held.get(&pending.crtc).map_or(0, |(_, load)| *load);
                held.insert(pending.crtc, (pending.connector, now.max(load(coming))));
            }
        }
        held
    }

    fn has_room(
        &self,
        held: impl Iterator<Item = (ConnectorId, u64)>,
        connector: ConnectorId,
        mode: Mode,
    ) -> bool {
        let Some(room) = self.room else {
            return true;
        };
        let others = held
            .filter(|(k, _)| *k != connector)
            .fold(0u64, |sum, (_, load)| sum.saturating_add(load));
        others.saturating_add(load(mode)) <= room
    }

    pub fn take_violations(&mut self) -> Vec<String> {
        std::mem::take(&mut self.violations)
    }

    pub fn leave_lit(&mut self, connector: ConnectorId, crtc: CrtcId, mode: Mode) {
        self.driving.insert(crtc, (connector, mode));
    }

    pub fn break_link(&mut self, connector: ConnectorId) -> bool {
        let lit = self.driving.values().any(|(k, _)| *k == connector);
        if !lit || !self.bad_links.insert(connector) {
            return false;
        }
        self.emit(Event::Hotplug);
        true
    }

    pub fn link_broken(&self, connector: ConnectorId) -> bool {
        self.bad_links.contains(&connector)
    }

    pub fn plug(&mut self, connector: ConnectorId, monitor: MonitorId) -> bool {
        let elsewhere = self.ports.values().any(|p| p.monitor == Some(monitor));
        if elsewhere || !self.monitors.contains_key(&monitor) {
            return false;
        }
        let Some(port) = self.ports.get_mut(&connector) else {
            return false;
        };
        if port.monitor.is_some() {
            return false;
        }
        port.monitor = Some(monitor);
        self.emit(Event::Hotplug);
        true
    }

    pub fn unplug(&mut self, connector: ConnectorId) -> bool {
        let Some(port) = self.ports.get_mut(&connector) else {
            return false;
        };
        if port.monitor.take().is_none() {
            return false;
        }
        self.emit(Event::Hotplug);
        true
    }

    pub fn retune(&mut self, monitor: MonitorId) -> bool {
        let Some(modes) = self.monitors.get_mut(&monitor) else {
            return false;
        };
        if modes.len() < 2 {
            return false;
        }
        modes.rotate_left(1);
        if self.ports.values().any(|p| p.monitor == Some(monitor)) {
            self.emit(Event::Hotplug);
        }
        true
    }

    pub fn offer(&mut self, monitor: MonitorId, modes: Vec<Mode>) -> bool {
        let Some(offered) = self.monitors.get_mut(&monitor) else {
            return false;
        };
        if modes.is_empty() || *offered == modes {
            return false;
        }
        *offered = modes;
        if self.ports.values().any(|p| p.monitor == Some(monitor)) {
            self.emit(Event::Hotplug);
        }
        true
    }

    pub fn route(&mut self, connector: ConnectorId, crtcs: Vec<CrtcId>) -> bool {
        let Some(port) = self.ports.get_mut(&connector) else {
            return false;
        };
        if port.crtcs == crtcs {
            return false;
        }
        port.crtcs = crtcs;
        self.emit(Event::Hotplug);
        true
    }

    pub fn drop_next(&mut self) {
        self.faults.drop = self.faults.drop.saturating_add(1);
    }

    pub fn duplicate_next(&mut self) {
        self.faults.duplicate = self.faults.duplicate.saturating_add(1);
    }

    pub fn fail_next(&mut self) {
        self.faults.fail = self.faults.fail.saturating_add(1);
    }

    pub fn stall_next(&mut self) {
        self.faults.stall = self.faults.stall.saturating_add(1);
    }

    pub fn stalled(&self) -> usize {
        self.stalled.len()
    }

    pub fn release_stalled(&mut self) {
        for stalled in std::mem::take(&mut self.stalled) {
            self.apply(stalled.connector, stalled.crtc, stalled.change);
            self.emit(Event::Completed {
                command: stalled.command,
                instance: stalled.instance,
                outcome: Outcome::Done,
            });
            if stalled.change != Change::Dark {
                self.retrained(stalled.connector);
            }
        }
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn pause(&mut self) {
        if self.last_notice_paused {
            return;
        }
        self.release_stalled();
        self.paused = true;
        self.last_notice_paused = true;
        self.queue.push_back(Event::Paused);
    }

    pub fn resume(&mut self) {
        if !self.last_notice_paused {
            return;
        }
        self.last_notice_paused = false;
        self.queue.push_back(Event::Resumed);
    }

    pub fn waking(&self) -> bool {
        self.asleep || self.waking || self.replacing > 0
    }

    pub fn announce_sleep(&mut self) {
        self.queue.push_back(Event::Sleeping);
    }

    pub fn sleep(&mut self) {
        self.release_stalled();
        self.asleep = true;
    }

    pub fn wake(&mut self) {
        if !self.asleep {
            return;
        }
        self.asleep = false;
        self.waking = true;
        let ports = &self.ports;
        let monitors = &self.monitors;
        self.driving.retain(|_, (connector, mode)| {
            ports
                .get(connector)
                .and_then(|p| p.monitor)
                .and_then(|m| monitors.get(&m))
                .is_some_and(|modes| modes.contains(mode))
        });
        self.queue.push_back(Event::Woke);
    }

    pub fn replace_card(&mut self) {
        self.driving.clear();
        self.bad_links.clear();
        self.stubborn.clear();
        self.replacing = self.replacing.saturating_add(1);
        self.queue.push_back(Event::CardReplaced);
        for stalled in std::mem::take(&mut self.stalled) {
            self.queue.push_back(Event::Completed {
                command: stalled.command,
                instance: stalled.instance,
                outcome: Outcome::Done,
            });
        }
    }

    pub fn never_answer_lighting(&mut self, connector: ConnectorId) {
        self.silent.push(connector);
    }

    pub fn refuse_lighting(&mut self, connector: ConnectorId) {
        self.refusing.push(connector);
    }

    pub fn find_no_room_to_light(&mut self, connector: ConnectorId) {
        self.grudging.push(connector);
    }

    pub fn keep_link_broken(&mut self, connector: ConnectorId) {
        self.stubborn.push(connector);
    }

    pub fn broken(&self) -> BTreeSet<ConnectorId> {
        self.silent
            .iter()
            .chain(&self.refusing)
            .chain(&self.grudging)
            .chain(&self.stubborn)
            .copied()
            .collect()
    }

    pub fn clear_passing_faults(&mut self) {
        self.faults = Faults::default();
    }

    pub fn clear_faults(&mut self) {
        self.faults = Faults::default();
        self.silent.clear();
        self.refusing.clear();
        self.grudging.clear();
        self.stubborn.clear();
    }

    pub fn reorder(&mut self, a: usize, b: usize) {
        let len = self.queue.len();
        if len < 2 {
            return;
        }
        let (i, j) = (a % len, b % len);
        let (low, high) = (i.min(j), i.max(j));
        if low == high {
            return;
        }
        let ends = [self.queue.get(low), self.queue.get(high)]
            .into_iter()
            .flatten()
            .filter(|e| !is_hardware(e))
            .count();
        let between = self
            .queue
            .range(low.saturating_add(1)..high)
            .filter(|e| !is_hardware(e))
            .count();
        if ends == 0 || (ends == 1 && between == 0) {
            self.queue.swap(low, high);
        }
    }

    pub fn replay(&mut self, k: usize) {
        let len = self.delivered.len();
        if len == 0 {
            return;
        }
        if let Some(event) = self.delivered.get(k % len).cloned() {
            self.queue.push_back(event);
        }
    }

    pub fn deliver(&mut self) -> Option<Event> {
        let event = self.queue.pop_front()?;
        if is_hardware(&event) {
            if self.delivered.len() >= REMEMBERED {
                self.delivered.pop_front();
            }
            self.delivered.push_back(event.clone());
        }
        if event == Event::Woke {
            self.waking = false;
        }
        if event == Event::CardReplaced {
            self.replacing = self.replacing.saturating_sub(1);
        }
        if event == Event::Resumed {
            self.leave_another_setup();
            self.paused = self.last_notice_paused;
        }
        Some(event)
    }

    pub fn carry_out(&mut self, command: &Command) {
        match *command {
            Command::Scan { scan } => {
                let snapshot = self.snapshot();
                self.emit(Event::Scanned { scan, snapshot });
            }
            Command::Reset { command } => {
                let outcome = self.reset();
                self.emit(Event::Reset { command, outcome });
            }
            Command::Enable {
                command,
                instance,
                connector,
                crtc,
                mode,
            } => {
                let change = Change::Light(mode);
                if let Some(outcome) = self
                    .enable(instance, connector, crtc, mode)
                    .or_else(|| self.stall(command, instance, connector, crtc, change))
                    && !self.silent.contains(&connector)
                {
                    self.emit(Event::Completed {
                        command,
                        instance,
                        outcome,
                    });
                    if outcome == Outcome::Done {
                        self.retrained(connector);
                    }
                }
            }
            Command::Disable {
                command,
                instance,
                connector,
                crtc,
            } => {
                if let Some(outcome) = self
                    .disable(instance, connector, crtc)
                    .or_else(|| self.stall(command, instance, connector, crtc, Change::Dark))
                {
                    self.emit(Event::Completed {
                        command,
                        instance,
                        outcome,
                    });
                }
            }
            Command::Test {
                command,
                instance,
                new,
                lowered,
            } => {
                let outcome = self.test(new, lowered);
                if !self.silent.contains(&new.connector) {
                    self.emit(Event::Completed {
                        command,
                        instance,
                        outcome,
                    });
                }
            }
        }
    }

    fn test(&mut self, new: Drive, lowered: Drive) -> Outcome {
        let pending = |drive: Drive| {
            self.stalled
                .iter()
                .any(|s| s.crtc == drive.crtc || s.connector == drive.connector)
        };
        if self.paused || pending(new) || pending(lowered) {
            return Outcome::Failed;
        }
        if !self.possible(new.connector).contains(&new.crtc) {
            self.violations.push(format!(
                "a test puts {:?} on {:?}, which cannot drive it",
                new.connector, new.crtc
            ));
            return Outcome::Failed;
        }
        if new.connector == lowered.connector || new.crtc == lowered.crtc {
            self.violations.push(format!(
                "a test names {:?} on {:?} as the new screen and as the lit one",
                new.connector, new.crtc
            ));
            return Outcome::Failed;
        }
        let offers = |drive: Drive| {
            self.ports
                .get(&drive.connector)
                .and_then(|p| p.monitor)
                .and_then(|m| self.monitors.get(&m))
                .is_some_and(|modes| modes.contains(&drive.mode))
        };
        let free = !self.driving.contains_key(&new.crtc)
            && !self.driving.values().any(|(k, _)| *k == new.connector);
        let lit = self
            .driving
            .get(&lowered.crtc)
            .is_some_and(|(k, _)| *k == lowered.connector);
        if !free || !lit || !offers(new) || !offers(lowered) || self.take_failure() {
            return Outcome::Failed;
        }
        if self.fits_beside((new.connector, new.mode), (lowered.connector, lowered.mode)) {
            Outcome::Done
        } else {
            Outcome::Refused
        }
    }

    fn stall(
        &mut self,
        command: CommandId,
        instance: InstanceId,
        connector: ConnectorId,
        crtc: CrtcId,
        change: Change,
    ) -> Option<Outcome> {
        if self.faults.stall == 0 {
            self.apply(connector, crtc, change);
            return Some(Outcome::Done);
        }
        self.faults.stall -= 1;
        self.stalled.push(Stalled {
            command,
            instance,
            connector,
            crtc,
            change,
        });
        None
    }

    fn retrained(&mut self, connector: ConnectorId) {
        if self.bad_links.contains(&connector) {
            self.emit(Event::Hotplug);
        }
    }

    fn apply(&mut self, connector: ConnectorId, crtc: CrtcId, change: Change) {
        match change {
            Change::Light(mode) => {
                let lit = self.driving.values().map(|(lit, at)| (*lit, load(*at)));
                if !self.has_room(lit, connector, mode) {
                    self.violations.push(format!(
                        "{connector:?} is lit at {mode:?}, for which the display has no room"
                    ));
                }
                self.driving.insert(crtc, (connector, mode));
                if !self.stubborn.contains(&connector) {
                    self.bad_links.remove(&connector);
                }
            }
            Change::Dark => {
                self.driving.remove(&crtc);
            }
        }
    }

    fn busy(&mut self, instance: InstanceId, connector: ConnectorId, crtc: CrtcId) -> bool {
        let Some(other) = self
            .stalled
            .iter()
            .find(|s| s.crtc == crtc || s.connector == connector)
            .copied()
        else {
            return false;
        };
        if other.instance != instance {
            self.violations.push(format!(
                "{instance:?} used {crtc:?} or {connector:?} while a command of {:?} on them is still pending",
                other.instance
            ));
        }
        true
    }

    fn reset(&mut self) -> Outcome {
        if self.paused || !self.stalled.is_empty() || self.take_failure() {
            return Outcome::Failed;
        }
        self.driving.clear();
        Outcome::Done
    }

    fn leave_another_setup(&mut self) {
        self.driving.clear();
        let plugged: Vec<(ConnectorId, MonitorId)> = self.plugged().into_iter().rev().collect();
        for (connector, monitor) in plugged {
            let mode = self.monitors.get(&monitor).and_then(|m| m.last().copied());
            let crtc = self
                .possible(connector)
                .into_iter()
                .rev()
                .find(|c| !self.driving.contains_key(c));
            if let (Some(mode), Some(crtc)) = (mode, crtc) {
                self.driving.insert(crtc, (connector, mode));
            }
        }
    }

    fn enable(
        &mut self,
        instance: InstanceId,
        connector: ConnectorId,
        crtc: CrtcId,
        mode: Mode,
    ) -> Option<Outcome> {
        if self.paused || self.busy(instance, connector, crtc) {
            return Some(Outcome::Failed);
        }
        if !self.possible(connector).contains(&crtc) {
            self.violations
                .push(format!("{crtc:?} cannot drive {connector:?}"));
            return Some(Outcome::Failed);
        }
        if let Some((other, _)) = self.driving.get(&crtc)
            && *other != connector
        {
            self.violations.push(format!(
                "enabling {connector:?} on {crtc:?}, which still drives {other:?}"
            ));
            return Some(Outcome::Failed);
        }
        if let Some(other) = self
            .driving
            .iter()
            .find(|(c, (k, _))| **c != crtc && *k == connector)
            .map(|(c, _)| *c)
        {
            self.violations.push(format!(
                "enabling {connector:?} on {crtc:?} while {other:?} still drives it"
            ));
            return Some(Outcome::Failed);
        }
        if self.refusing.contains(&connector) || self.take_failure() {
            return Some(Outcome::Failed);
        }
        let fits = self
            .ports
            .get(&connector)
            .and_then(|p| p.monitor)
            .and_then(|m| self.monitors.get(&m))
            .is_some_and(|modes| modes.contains(&mode));
        if !fits {
            return Some(Outcome::Failed);
        }
        let refused = self.grudging.contains(&connector) || !self.fits(connector, mode);
        refused.then_some(Outcome::Refused)
    }

    fn disable(
        &mut self,
        instance: InstanceId,
        connector: ConnectorId,
        crtc: CrtcId,
    ) -> Option<Outcome> {
        if self.paused || self.busy(instance, connector, crtc) {
            return Some(Outcome::Failed);
        }
        if !self.crtcs.contains(&crtc) {
            self.violations.push(format!("disabling unknown {crtc:?}"));
            return Some(Outcome::Failed);
        }
        if let Some((other, _)) = self.driving.get(&crtc)
            && *other != connector
        {
            self.violations.push(format!(
                "disabling {crtc:?} for {connector:?}, but it drives {other:?}"
            ));
            return Some(Outcome::Failed);
        }
        self.take_failure().then_some(Outcome::Failed)
    }

    fn take_failure(&mut self) -> bool {
        if self.faults.fail == 0 {
            return false;
        }
        self.faults.fail -= 1;
        true
    }

    fn emit(&mut self, event: Event) {
        if self.asleep && event == Event::Hotplug {
            return;
        }
        if self.faults.drop > 0 {
            self.faults.drop -= 1;
            return;
        }
        if self.faults.duplicate > 0 {
            self.faults.duplicate -= 1;
            self.queue.push_back(event.clone());
        }
        self.queue.push_back(event);
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            crtcs: self.crtcs.clone(),
            connectors: self
                .ports
                .iter()
                .map(|(id, port)| ConnectorReport {
                    id: *id,
                    crtcs: port.crtcs.clone(),
                    link: if self.bad_links.contains(id) {
                        Link::Bad
                    } else {
                        Link::Good
                    },
                    monitor: port.monitor.and_then(|m| {
                        self.monitors.get(&m).map(|modes| MonitorReport {
                            id: m,
                            modes: modes.clone(),
                        })
                    }),
                })
                .collect(),
        }
    }
}

fn is_hardware(event: &Event) -> bool {
    !matches!(
        event,
        Event::Paused | Event::Resumed | Event::Sleeping | Event::Woke | Event::CardReplaced
    )
}

fn load(mode: Mode) -> u64 {
    u64::from(mode.width)
        .saturating_mul(u64::from(mode.height))
        .saturating_mul(u64::from(mode.refresh_mhz))
}

#[cfg(test)]
mod tests {
    use bach_model::{Command, CommandId, ConnectorId, CrtcId, Event, InstanceId, Outcome};

    use crate::sample;

    fn light(command: u64) -> Command {
        Command::Enable {
            command: CommandId(command),
            instance: InstanceId(1),
            connector: ConnectorId(1),
            crtc: CrtcId(0),
            mode: sample::mode(2560, 1440),
        }
    }

    fn answer(command: u64, outcome: Outcome) -> Option<Event> {
        Some(Event::Completed {
            command: CommandId(command),
            instance: InstanceId(1),
            outcome,
        })
    }

    #[test]
    fn a_mode_set_for_an_empty_connector_fails_whether_or_not_it_would_stall() {
        let mut fake = sample::fake(1, &[0b1]);
        fake.carry_out(&light(1));
        assert_eq!(fake.deliver(), answer(1, Outcome::Failed));

        fake.stall_next();
        fake.carry_out(&light(2));
        assert_eq!(fake.stalled(), 0);
        assert_eq!(fake.deliver(), answer(2, Outcome::Failed));
        fake.release_stalled();
        assert_eq!(fake.deliver(), None);
        assert!(fake.driving().is_empty());
        assert!(fake.take_violations().is_empty());
    }

    #[test]
    fn a_stalled_mode_set_takes_effect_and_answers_only_when_released() {
        let mut fake = sample::fake(1, &[0b1]);
        assert!(fake.plug(ConnectorId(1), bach_model::MonitorId(1)));
        assert_eq!(fake.deliver(), Some(Event::Hotplug));
        fake.stall_next();
        fake.carry_out(&light(1));
        assert_eq!(fake.stalled(), 1);
        assert_eq!(fake.deliver(), None);
        assert!(fake.driving().is_empty());

        fake.release_stalled();
        assert_eq!(fake.deliver(), answer(1, Outcome::Done));
        assert_eq!(fake.driving().len(), 1);
    }
}

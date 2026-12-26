use std::collections::{BTreeMap, BTreeSet};

use bach_model::{
    Command, CommandId, Config, ConnectorId, CrtcId, Drive, Event, Hold, InstanceId, Mode, Model,
    MonitorId, Outcome, Phase, ScanId, Snapshot, Time,
};

use crate::fake::Fake;

const SETTLE_ROUNDS: usize = 64;
const EVENTS_PER_ROUND: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Output {
        command: CommandId,
        instance: InstanceId,
    },
    Reset {
        command: CommandId,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub turns: u64,
    pub stale: u64,
    pub failed: u64,
    pub timed_out: u64,
    pub refused: u64,
    pub pauses: u64,
    pub wakes: u64,
    pub replacements: u64,
    pub stalls: u64,
    pub retried: u64,
    pub breaks: u64,
    pub tested: u64,
    pub fitted: u64,
    pub standbys: u64,
}

type Question = (InstanceId, [u32; 3], ConnectorId, [u32; 3]);

pub struct Rig {
    pub model: Model,
    pub fake: Fake,
    pub now: Time,
    pub sent: Vec<Command>,
    pub tally: Tally,
    config: Config,
    problems: Vec<String>,
    resetting: bool,
    scan_needed: bool,
    told_paused: bool,
    told_asleep: bool,
    told_standby: bool,
    unanswered_change: Option<(Change, Time)>,
    unanswered_scan: Option<(ScanId, Time)>,
    failed_at: BTreeMap<InstanceId, Time>,
    reset_failed_at: Option<Time>,
    lighting: Option<(InstanceId, Mode)>,
    refused: BTreeMap<InstanceId, (Mode, Time)>,
    looked: Option<Snapshot>,
    darkening: Option<InstanceId>,
    breaks: u32,
    whole_since: Option<Time>,
    reset_not_before: Option<Time>,
    testing: Option<InstanceId>,
    asked: BTreeMap<Question, Time>,
}

impl Rig {
    pub fn new(fake: Fake, config: Config) -> Rig {
        let now = Time(0);
        let mut rig = Rig {
            model: Model::new(config, now),
            fake,
            now,
            sent: Vec::new(),
            tally: Tally::default(),
            config,
            problems: Vec::new(),
            resetting: true,
            scan_needed: true,
            told_paused: false,
            told_asleep: false,
            told_standby: false,
            unanswered_change: None,
            unanswered_scan: None,
            failed_at: BTreeMap::new(),
            reset_failed_at: None,
            lighting: None,
            refused: BTreeMap::new(),
            looked: None,
            darkening: None,
            breaks: 0,
            whole_since: None,
            reset_not_before: None,
            testing: None,
            asked: BTreeMap::new(),
        };
        rig.turn(0);
        rig
    }

    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    pub fn turn(&mut self, events: usize) {
        for _ in 0..events {
            let Some(event) = self.fake.deliver() else {
                break;
            };
            self.feed(event);
        }
        self.expire();
        let commands = self.model.reconcile(self.now);
        self.tally.turns += 1;
        self.vet(&commands);
        for command in &commands {
            self.fake.carry_out(command);
        }
        self.sent.extend(commands);
        self.check();
        self.check_wake();
    }

    pub fn inject(&mut self, event: Event) {
        self.feed(event);
        self.check();
    }

    pub fn wait(&mut self, millis: u64) {
        self.now = self.now.after(millis);
        self.turn(0);
    }

    pub fn drain(&mut self) {
        let mut budget = EVENTS_PER_ROUND;
        while self.fake.pending() > 0 && budget > 0 {
            self.turn(1);
            budget -= 1;
        }
    }

    pub fn settle(&mut self) -> Result<(), String> {
        self.fake.clear_faults();
        self.fake.release_stalled();
        self.fake.resume();
        if self.told_standby {
            self.inject(Event::Roused);
        }
        let mut calm = 0;
        for _ in 0..SETTLE_ROUNDS {
            self.drain();
            if self.quiet() && self.converged().is_ok() {
                calm += 1;
                if calm >= 2 {
                    return Ok(());
                }
            } else {
                calm = 0;
            }
            let Some(wake) = self.model.wake_at(self.now) else {
                return Err("the model still waits behind its gate".to_string());
            };
            self.now = wake.max(self.now.after(1));
            self.turn(0);
        }
        self.converged()
            .and_then(|()| Err("the model never went quiet".to_string()))
    }

    pub fn settle_around_broken_screens(&mut self, millis: u64) -> Result<(), String> {
        self.fake.clear_passing_faults();
        self.fake.release_stalled();
        self.fake.resume();
        if self.told_standby {
            self.inject(Event::Roused);
        }
        let deadline = self.now.after(millis);
        while self.now < deadline {
            self.drain();
            let wake = self.model.wake_at(self.now).unwrap_or(deadline);
            self.now = wake.max(self.now.after(1)).min(deadline);
            self.turn(0);
        }
        self.drain();
        self.healthy_screens_are_lit()
    }

    pub fn healthy_screens_are_lit(&self) -> Result<(), String> {
        let broken = self.fake.broken();
        let published = self.model.published();
        for (connector, monitor) in self.fake.plugged() {
            if broken.contains(&connector) {
                continue;
            }
            match published.iter().find(|p| p.connector == connector) {
                Some(p) => {
                    if p.monitor != monitor || Some(p.mode) != self.best(connector, monitor) {
                        return Err(format!(
                            "{connector:?} shows {:?} at {:?}",
                            p.monitor, p.mode
                        ));
                    }
                    if self.fake.link_broken(connector) {
                        return Err(format!("{connector:?} shows nothing, its link is broken"));
                    }
                }
                None => {
                    let lit = |k: &ConnectorId| published.iter().any(|p| p.connector == *k);
                    let spare = self.fake.possible(connector).into_iter().find(|c| {
                        self.fake
                            .driving()
                            .get(c)
                            .is_none_or(|(k, _)| *k == connector || broken.contains(k) && !lit(k))
                    });
                    if let Some(crtc) = spare
                        && self.best(connector, monitor).is_some()
                    {
                        return Err(format!(
                            "{connector:?} is dark although no healthy screen uses {crtc:?}"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn quiet(&self) -> bool {
        self.fake.pending() == 0 && self.model.in_flight().is_none() && !self.model.scanning()
    }

    pub fn converged(&self) -> Result<(), String> {
        let plugged = self.fake.plugged();
        let observed: BTreeMap<ConnectorId, MonitorId> = self
            .model
            .observed()
            .map(|s| {
                s.connectors
                    .iter()
                    .filter_map(|r| r.monitor.as_ref().map(|m| (r.id, m.id)))
                    .collect()
            })
            .unwrap_or_default();
        if observed != plugged {
            return Err(format!(
                "the model sees {observed:?} but {plugged:?} is plugged in"
            ));
        }
        let published = self.model.published();
        for (connector, monitor) in &plugged {
            match published.iter().find(|p| p.connector == *connector) {
                Some(p) => {
                    if p.monitor != *monitor {
                        return Err(format!("{connector:?} shows {:?}", p.monitor));
                    }
                    let best = self.best(*connector, *monitor);
                    if Some(p.mode) != best {
                        return Err(format!(
                            "{connector:?} runs {:?}, not {best:?}, the best mode that fits",
                            p.mode
                        ));
                    }
                    if self.fake.link_broken(*connector) {
                        return Err(format!("{connector:?} shows nothing, its link is broken"));
                    }
                }
                None => {
                    let idle = self.fake.possible(*connector).into_iter().find(|c| {
                        self.fake
                            .driving()
                            .get(c)
                            .is_none_or(|(k, _)| k == connector)
                    });
                    if let Some(crtc) = idle
                        && self.best(*connector, *monitor).is_some()
                    {
                        return Err(format!("{connector:?} is dark although {crtc:?} is idle"));
                    }
                    if idle.is_some()
                        && let Some((lit, lower)) = self.could_give_way(*connector, *monitor)
                    {
                        return Err(format!(
                            "{connector:?} is dark although it would fit if {lit:?} ran {lower:?}"
                        ));
                    }
                }
            }
        }
        let lit: BTreeMap<CrtcId, (ConnectorId, Mode)> = published
            .iter()
            .map(|p| (p.crtc, (p.connector, p.mode)))
            .collect();
        if &lit != self.fake.driving() {
            return Err(format!(
                "the hardware drives {:?} but the model publishes {lit:?}",
                self.fake.driving()
            ));
        }
        if self.model.outputs().len() != plugged.len() {
            return Err(format!(
                "{} outputs for {} monitors",
                self.model.outputs().len(),
                plugged.len()
            ));
        }
        Ok(())
    }

    pub fn best(&self, connector: ConnectorId, monitor: MonitorId) -> Option<Mode> {
        from_the_best_down(self.fake.modes(monitor))
            .into_iter()
            .find(|mode| self.fake.fits(connector, *mode))
    }

    pub fn could_give_way(
        &self,
        connector: ConnectorId,
        monitor: MonitorId,
    ) -> Option<(ConnectorId, Mode)> {
        let put_aside =
            self.model.outputs().iter().any(|(id, o)| {
                o.wanted() && o.connector == connector && self.model.quarantined(*id)
            });
        if put_aside {
            return None;
        }
        let smallest = from_the_best_down(self.fake.modes(monitor)).pop()?;
        self.model.published().into_iter().find_map(|lit| {
            from_the_best_down(self.fake.modes(lit.monitor))
                .into_iter()
                .skip_while(|mode| *mode != lit.mode)
                .skip(1)
                .find(|lower| {
                    self.fake
                        .fits_beside((connector, smallest), (lit.connector, *lower))
                })
                .map(|lower| (lit.connector, lower))
        })
    }

    pub fn lit_as_many_as_possible(&self) -> Result<(), String> {
        let plugged: Vec<Vec<CrtcId>> = self
            .fake
            .plugged()
            .keys()
            .map(|c| self.fake.possible(*c))
            .collect();
        let best = most_lit(&plugged, &mut BTreeSet::new());
        let lit = self.model.published().len();
        if lit < best {
            return Err(format!("{lit} screens lit where {best} could be"));
        }
        Ok(())
    }

    pub fn nap(&mut self, notice: bool, change: impl FnOnce(&mut Fake)) {
        if notice {
            self.fake.announce_sleep();
            let mut budget = EVENTS_PER_ROUND;
            while !self.told_asleep && self.fake.pending() > 0 && budget > 0 {
                self.turn(1);
                budget -= 1;
            }
        }
        self.fake.sleep();
        change(&mut self.fake);
        self.fake.wake();
    }

    fn told_gated(&self) -> bool {
        self.told_paused || self.told_asleep
    }

    fn gate_moved(&mut self, opening: bool) {
        self.unanswered_change = None;
        self.unanswered_scan = None;
        self.testing = None;
        if opening {
            self.resetting = true;
            self.scan_needed = true;
            self.failed_at.clear();
            self.reset_failed_at = None;
            self.reset_not_before = None;
        }
    }

    fn problem(&mut self, text: String) {
        self.problems.push(text);
    }

    fn expire(&mut self) {
        let now = self.now;
        if self
            .unanswered_scan
            .take_if(|(_, sent)| now >= sent.after(self.config.scan_timeout))
            .is_some()
        {
            self.tally.timed_out += 1;
        }
        if let Some((change, _)) = self
            .unanswered_change
            .take_if(|(_, sent)| now >= sent.after(self.config.command_timeout))
        {
            self.tally.timed_out += 1;
            self.testing = None;
            match change {
                Change::Output { instance, .. } => {
                    self.failed_at.insert(instance, now);
                }
                Change::Reset { .. } => self.reset_failed_at = Some(now),
            }
        }
    }

    fn feed(&mut self, event: Event) {
        let inert = self.must_be_inert(&event);
        if inert {
            self.tally.stale += 1;
        } else {
            match &event {
                Event::Completed { .. } => self.unanswered_change = None,
                Event::Reset { outcome, .. } => {
                    self.unanswered_change = None;
                    match outcome {
                        Outcome::Done => {
                            self.resetting = false;
                            self.whole_since = Some(self.now);
                        }
                        Outcome::Failed | Outcome::Refused => {
                            self.reset_failed_at = Some(self.now);
                        }
                    }
                }
                Event::Scanned { snapshot, .. } => {
                    self.unanswered_scan = None;
                    self.scan_needed = false;
                    if self.looked.as_ref() != Some(snapshot) {
                        self.lighting = None;
                        self.refused.clear();
                        self.asked.clear();
                    }
                    self.looked = Some(snapshot.clone());
                }
                Event::Paused => {
                    self.tally.pauses += 1;
                    self.told_paused = true;
                    self.gate_moved(false);
                }
                Event::Sleeping => {
                    self.told_asleep = true;
                    self.gate_moved(false);
                }
                Event::Resumed => {
                    self.told_paused = false;
                    self.gate_moved(true);
                }
                Event::Woke => {
                    self.tally.wakes += 1;
                    self.told_asleep = false;
                    self.gate_moved(true);
                }
                Event::CardReplaced => {
                    self.tally.replacements += 1;
                    let open = !self.told_gated();
                    self.gate_moved(open);
                }
                Event::Broken => {
                    self.tally.breaks += 1;
                    let again = self
                        .whole_since
                        .is_none_or(|since| self.now < since.after(self.config.rescan_every));
                    self.breaks = if again {
                        self.breaks.saturating_add(1)
                    } else {
                        1
                    };
                    self.whole_since = None;
                    let open = !self.told_gated();
                    let waited = self.resetting && self.change_in_flight().is_none();
                    let owed = (self.reset_failed_at, self.reset_not_before);
                    self.gate_moved(open);
                    if open && waited {
                        (self.reset_failed_at, self.reset_not_before) = owed;
                    } else if open && self.breaks > 1 {
                        self.reset_not_before = Some(self.now.after(self.config.first_backoff));
                    }
                }
                Event::Standby => {
                    self.tally.standbys += 1;
                    self.told_standby = true;
                    if !self.resetting {
                        let open = !self.told_gated();
                        self.gate_moved(open);
                    }
                }
                Event::Roused => self.told_standby = false,
                Event::Stalled { .. } => self.tally.stalls += 1,
                Event::Retry => {
                    let aside: Vec<InstanceId> = self
                        .model
                        .outputs()
                        .keys()
                        .copied()
                        .filter(|instance| self.model.quarantined(*instance))
                        .collect();
                    self.tally.retried += aside.len() as u64;
                    for instance in aside {
                        self.failed_at.remove(&instance);
                    }
                }
                Event::Hotplug => {}
            }
        }
        let before = inert.then(|| self.model.clone());
        let lit = self.lit_on(&event);
        self.model.handle(event.clone(), self.now);
        if let Some(instance) = lit
            && self
                .model
                .outputs()
                .get(&instance)
                .is_some_and(|output| matches!(output.hold, Hold::Unknown { .. }))
        {
            self.failed_at.insert(instance, self.now);
        }
        if let Some(before) = before
            && before != self.model
        {
            self.problem(format!("a stale event changed the model: {event:?}"));
        }
        if inert {
            return;
        }
        let (lighting, darkening, testing) = match event {
            Event::Completed { .. } => (
                self.lighting.take(),
                self.darkening.take(),
                self.testing.take(),
            ),
            _ => (None, None, None),
        };
        match event {
            Event::Completed {
                instance, outcome, ..
            } if testing == Some(instance) => match outcome {
                Outcome::Done => self.tally.fitted += 1,
                Outcome::Refused => {}
                Outcome::Failed => {
                    self.tally.failed += 1;
                    self.failed_at.insert(instance, self.now);
                }
            },
            Event::Completed {
                instance,
                outcome: Outcome::Failed,
                ..
            } => {
                self.tally.failed += 1;
                self.failed_at.insert(instance, self.now);
            }
            Event::Completed {
                instance,
                outcome: Outcome::Refused,
                ..
            } => {
                self.tally.refused += 1;
                if let Some((lit, mode)) = lighting
                    && lit == instance
                {
                    self.refused.insert(instance, (mode, self.now));
                }
                if darkening == Some(instance) {
                    self.failed_at.insert(instance, self.now);
                }
            }
            Event::Hotplug | Event::Scanned { .. } | Event::Stalled { .. } | Event::Retry => {}
            Event::Completed { .. } if !done(&event) => {}
            Event::Completed { .. } => {
                self.refused.clear();
                self.asked.clear();
            }
            _ => {
                self.refused.clear();
                self.asked.clear();
                self.looked = None;
            }
        }
    }

    fn lit_on(&self, event: &Event) -> Option<InstanceId> {
        let Event::Stalled { crtc } = *event else {
            return None;
        };
        self.model.outputs().iter().find_map(|(id, output)| {
            matches!(output.hold, Hold::Lit { crtc: lit, .. } if lit == crtc).then_some(*id)
        })
    }

    fn change_in_flight(&self) -> Option<Change> {
        self.unanswered_change.map(|(change, _)| change)
    }

    fn must_be_inert(&self, event: &Event) -> bool {
        match *event {
            Event::Completed {
                command, instance, ..
            } => self.change_in_flight() != Some(Change::Output { command, instance }),
            Event::Reset { command, .. } => {
                self.change_in_flight() != Some(Change::Reset { command })
            }
            Event::Scanned { scan, .. } => self.unanswered_scan.map(|(s, _)| s) != Some(scan),
            Event::Hotplug
            | Event::Stalled { .. }
            | Event::Retry
            | Event::Paused
            | Event::Resumed
            | Event::Sleeping
            | Event::Woke
            | Event::CardReplaced
            | Event::Broken => false,
            Event::Standby => self.told_standby,
            Event::Roused => !self.told_standby,
        }
    }

    fn vet(&mut self, commands: &[Command]) {
        if self.told_gated() && !commands.is_empty() {
            self.problem(format!("commands while paused or asleep: {commands:?}"));
        }
        for command in commands {
            let change = match *command {
                Command::Scan { scan } => {
                    if let Some((earlier, _)) = self.unanswered_scan.replace((scan, self.now)) {
                        self.problem(format!("{command:?} while {earlier:?} is unanswered"));
                    }
                    if self
                        .reset_not_before
                        .is_some_and(|earliest| self.now < earliest)
                    {
                        self.problem(
                            "the model looked at the card again at once, although it broke twice in a row"
                                .to_string(),
                        );
                    }
                    continue;
                }
                Command::Reset { command } => {
                    if let Some(failed) = self.reset_failed_at.take()
                        && self.now < failed.after(self.config.first_backoff)
                    {
                        self.problem("the reset was retried too soon after a failure".to_string());
                    }
                    if let Some(earliest) = self.reset_not_before.take()
                        && self.now < earliest
                    {
                        self.problem(
                            "the display was reset at once, although the model broke twice in a row"
                                .to_string(),
                        );
                    }
                    Change::Reset { command }
                }
                Command::Enable {
                    command,
                    instance,
                    mode,
                    ..
                } => {
                    self.lighting = Some((instance, mode));
                    self.darkening = None;
                    self.testing = None;
                    if let Some((refused, at)) = self.refused.remove(&instance)
                        && refused == mode
                        && self.now < at.after(self.config.first_backoff)
                    {
                        self.problem(format!(
                            "{instance:?} asked again for {mode:?}, which was refused a moment ago"
                        ));
                    }
                    Change::Output { command, instance }
                }
                Command::Disable {
                    command, instance, ..
                } => {
                    self.lighting = None;
                    self.darkening = Some(instance);
                    self.testing = None;
                    Change::Output { command, instance }
                }
                Command::Test {
                    command,
                    instance,
                    new,
                    lowered,
                } => {
                    self.lighting = None;
                    self.darkening = None;
                    self.testing = Some(instance);
                    self.tally.tested += 1;
                    let size = |mode: Mode| [mode.width, mode.height, mode.refresh_mhz];
                    let question = (
                        instance,
                        size(new.mode),
                        lowered.connector,
                        size(lowered.mode),
                    );
                    if let Some(at) = self.asked.insert(question, self.now)
                        && self.now < at.after(self.config.rescan_every)
                    {
                        self.problem(format!(
                            "{command:?} asks again what was asked a moment ago, although nothing changed"
                        ));
                    }
                    Change::Output { command, instance }
                }
            };
            if let Some((earlier, _)) = self.unanswered_change.replace((change, self.now)) {
                self.problem(format!("{command:?} while {earlier:?} is unanswered"));
            }
        }
        for command in commands {
            if let Command::Enable { instance, .. }
            | Command::Disable { instance, .. }
            | Command::Test { instance, .. } = *command
                && let Some(failed) = self.failed_at.remove(&instance)
                && self.now < failed.after(self.config.first_backoff)
            {
                self.problem(format!("{instance:?} retried too soon after a failure"));
            }
            if self.resetting && !matches!(command, Command::Scan { .. } | Command::Reset { .. }) {
                self.problem(format!("{command:?} before the display was reset"));
            }
            if self.scan_needed && matches!(command, Command::Enable { .. } | Command::Test { .. })
            {
                self.problem(format!("{command:?} before any scan was answered"));
            }
            if self.told_standby && matches!(command, Command::Enable { .. }) {
                self.problem(format!("{command:?} although the screens are asked off"));
            }
            let problem = match *command {
                Command::Scan { .. } | Command::Reset { .. } => None,
                Command::Enable { instance, crtc, .. } => self.vet_enable(instance, crtc),
                Command::Disable { instance, crtc, .. } => self.vet_disable(instance, crtc),
                Command::Test {
                    instance,
                    new,
                    lowered,
                    ..
                } => self.vet_test(instance, new, lowered),
            };
            if let Some(problem) = problem {
                self.problem(problem);
            }
        }
    }

    fn vet_enable(&self, instance: InstanceId, crtc: CrtcId) -> Option<String> {
        let outputs = self.model.outputs();
        let Some(output) = outputs.get(&instance) else {
            return Some(format!("enable for unknown {instance:?}"));
        };
        if !output.wanted() {
            return Some(format!("enable for retiring {instance:?}"));
        }
        let holder = outputs
            .iter()
            .find(|(id, o)| **id != instance && o.hold.crtc() == Some(crtc));
        holder.map(|(id, _)| format!("{instance:?} takes {crtc:?} from {id:?}"))
    }

    fn vet_test(&self, instance: InstanceId, new: Drive, lowered: Drive) -> Option<String> {
        let outputs = self.model.outputs();
        let Some(output) = outputs.get(&instance) else {
            return Some(format!("a test for unknown {instance:?}"));
        };
        if !output.wanted() || output.hold != Hold::Nothing || output.connector != new.connector {
            return Some(format!(
                "a test for {instance:?}, which is no dark monitor at {:?}",
                new.connector
            ));
        }
        if from_the_best_down(&output.modes).pop() != Some(new.mode) {
            return Some(format!(
                "a test for {instance:?} at {:?}, which is not its smallest picture",
                new.mode
            ));
        }
        if outputs.values().any(|o| o.hold.crtc() == Some(new.crtc)) {
            return Some(format!(
                "a test for {instance:?} on {:?}, which is held",
                new.crtc
            ));
        }
        let lit = outputs.values().find(|o| {
            o.connector == lowered.connector
                && o.phase == Phase::Active
                && o.hold.crtc() == Some(lowered.crtc)
        });
        let Some(Hold::Lit { mode, .. }) = lit.map(|o| o.hold) else {
            return Some(format!(
                "a test lowers {:?} on {:?}, which is not lit there",
                lowered.connector, lowered.crtc
            ));
        };
        let modes = lit.map(|o| o.modes.as_slice()).unwrap_or_default();
        let lower = from_the_best_down(modes)
            .into_iter()
            .skip_while(|rung| *rung != mode)
            .skip(1)
            .any(|rung| rung == lowered.mode);
        (!lower).then(|| {
            format!(
                "a test lowers {:?} from {mode:?} to {:?}, which is not lower",
                lowered.connector, lowered.mode
            )
        })
    }

    fn vet_disable(&self, instance: InstanceId, crtc: CrtcId) -> Option<String> {
        let Some(output) = self.model.outputs().get(&instance) else {
            return Some(format!("disable for unknown {instance:?}"));
        };
        (output.hold.crtc() != Some(crtc))
            .then(|| format!("{instance:?} disables {crtc:?}, which it does not hold"))
    }

    fn check(&mut self) {
        for violation in self.fake.take_violations() {
            self.problem(violation);
        }
        let mut found = Vec::new();
        if let Some(broken) = self.model.broken() {
            found.push(format!("the model finds itself broken: {broken}"));
        }
        let outputs = self.model.outputs();
        let bound = self
            .fake
            .connector_count()
            .saturating_add(self.fake.crtc_count())
            .saturating_add(1);
        if outputs.len() > bound {
            found.push(format!("{} outputs, more than {bound}", outputs.len()));
        }
        let mut connectors = BTreeSet::new();
        let mut monitors = BTreeSet::new();
        let mut crtcs = BTreeSet::new();
        for (id, o) in outputs {
            if o.wanted() && !connectors.insert(o.connector) {
                found.push(format!("two live outputs on {:?}", o.connector));
            }
            if o.wanted() && !monitors.insert(o.monitor) {
                found.push(format!("two live outputs for {:?}", o.monitor));
            }
            if let Some(crtc) = o.hold.crtc()
                && !crtcs.insert(crtc)
            {
                found.push(format!("two outputs hold {crtc:?}"));
            }
            let consistent = match o.phase {
                Phase::Discovered => o.hold == Hold::Nothing,
                Phase::Initializing => {
                    o.hold == Hold::Nothing
                        && self.model.in_flight().is_some_and(|f| f.instance == *id)
                }
                Phase::Active => matches!(o.hold, Hold::Lit { .. }),
                Phase::Recovering => matches!(o.hold, Hold::Unknown { .. }),
                Phase::Suspended => self.told_gated() || self.resetting,
                Phase::Retiring => true,
            };
            if !consistent {
                found.push(format!("{id:?} is {:?} holding {:?}", o.phase, o.hold));
            }
        }
        let published = self.model.published();
        if (self.told_gated() || self.resetting) && !published.is_empty() {
            found.push("outputs published while paused, asleep or before the reset".to_string());
        }
        if self.told_standby && !published.is_empty() {
            found.push("outputs published although the screens are asked off".to_string());
        }
        let busy = self.model.in_flight().map(|f| f.action.crtc());
        let ours = !self.fake.paused() && !self.fake.waking();
        let dark = self.told_standby && !self.told_gated() && !self.model.needs_reset();
        if dark && ours && !self.fake.driving().is_empty() {
            found.push(format!(
                "the hardware drives {:?} although the screens are asked off and the display was reset",
                self.fake.driving()
            ));
        }
        for p in published.iter().filter(|_| ours) {
            match self.fake.driving().get(&p.crtc) {
                Some((connector, mode)) => {
                    if *connector != p.connector {
                        found.push(format!(
                            "{:?} is published on {:?}, which drives {connector:?}",
                            p.connector, p.crtc
                        ));
                    } else if *mode != p.mode && busy != Some(p.crtc) {
                        found.push(format!(
                            "{:?} is published at {:?} but runs {mode:?}",
                            p.connector, p.mode
                        ));
                    }
                }
                None => found.push(format!(
                    "{:?} is published on {:?}, which is off",
                    p.connector, p.crtc
                )),
            }
        }
        let mut edge = 0u32;
        for p in &published {
            if p.x != edge {
                found.push(format!(
                    "{:?} is placed at {}, not at {edge}, next to its neighbour",
                    p.connector, p.x
                ));
            }
            edge = p.x.saturating_add(p.mode.width);
        }
        for text in found {
            self.problem(text);
        }
    }

    fn check_wake(&mut self) {
        let Some(wake) = self.model.wake_at(self.now) else {
            if !self.told_gated() {
                self.problem(
                    "no time to be woken at, although nothing closed the gate".to_string(),
                );
            }
            return;
        };
        if self.told_gated() {
            self.problem(format!(
                "asked to be woken at {wake:?} while paused or asleep"
            ));
            return;
        }
        if wake <= self.now {
            self.problem(format!("asked to be woken at {wake:?}, which is not later"));
            return;
        }
        let just_before = Time(wake.0 - 1);
        if just_before <= self.now {
            return;
        }
        let mut probe = self.model.clone();
        let early = probe.reconcile(just_before);
        if !early.is_empty() || probe != self.model {
            self.problem(format!(
                "asked to be woken at {wake:?}, but would already act at {just_before:?}: {early:?}"
            ));
        }
    }
}

fn from_the_best_down(modes: &[Mode]) -> Vec<Mode> {
    let Some(top) = modes.first() else {
        return Vec::new();
    };
    let mut kept: Vec<Mode> = Vec::new();
    for mode in modes {
        let same_picture = (mode.width, mode.height) == (top.width, top.height);
        if mode.width <= top.width
            && mode.height <= top.height
            && (!same_picture || mode.refresh_mhz <= top.refresh_mhz)
            && !kept.contains(mode)
        {
            kept.push(*mode);
        }
    }
    kept.sort_by_key(|mode| {
        std::cmp::Reverse((
            u64::from(mode.width) * u64::from(mode.height),
            mode.width,
            mode.refresh_mhz,
        ))
    });
    kept
}

fn done(event: &Event) -> bool {
    matches!(
        event,
        Event::Completed {
            outcome: Outcome::Done,
            ..
        }
    )
}

fn most_lit(connectors: &[Vec<CrtcId>], used: &mut BTreeSet<CrtcId>) -> usize {
    let Some((first, rest)) = connectors.split_first() else {
        return 0;
    };
    let mut best = most_lit(rest, used);
    for crtc in first {
        if used.insert(*crtc) {
            best = best.max(1 + most_lit(rest, used));
            used.remove(crtc);
        }
    }
    best
}

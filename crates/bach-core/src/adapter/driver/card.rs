use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use bach_model::{
    Command, Config, Connected, ConnectorId, CrtcId, Drive, Hold, InstanceId, Link, Mode, Model,
    Phase, Time,
};

use crate::control;

use super::super::repeats::Repeats;
use super::super::{
    Called, CardId, Directory, Doubts, Order, Picture, Probing, Rereads, Socket, Unlit,
};
use super::super::{called, monitors};
use super::{LINK_BROKEN, STALLED, hopeless, mode_seen};

#[derive(Clone, Copy)]
pub(super) struct Offer {
    pub(super) since: Instant,
    pub(super) asked: Instant,
}

pub(super) enum Under {
    Command(Command),
    Darkening,
    Left,
}

pub(super) struct Plugged {
    pub(super) socket: Socket,
    pub(super) monitor: Connected,
    pub(super) called: Called,
    pub(super) modes: Vec<Mode>,
    pub(super) hopeless: bool,
}

pub(super) struct Card<M> {
    pub(super) id: CardId,
    pub(super) model: Model,
    pub(super) directory: Directory<M>,
    pub(super) plugged: Vec<Plugged>,
    pub(super) probing: Probing,
    pub(super) rereads: Rereads,
    pub(super) reread_raised: bool,
    pub(super) doubts: Doubts,
    pub(super) offer: Option<Offer>,
    pub(super) under: Option<Under>,
    pub(super) held: Option<Command>,
    pub(super) undrained: bool,
    pub(super) away: bool,
    pub(super) dark_asleep: bool,
    pub(super) current: bool,
    pub(super) repeats: Repeats,
    pub(super) troubles: BTreeMap<InstanceId, String>,
    pub(super) gives: Option<(ConnectorId, Mode, InstanceId, ConnectorId)>,
    pub(super) gave_way: BTreeMap<InstanceId, InstanceId>,
    pub(super) untested: Option<String>,
    pub(super) aside: BTreeSet<InstanceId>,
    pub(super) untold_fault: bool,
}

impl<M> Card<M> {
    pub(super) fn new(id: CardId, config: Config) -> Self {
        let mut probing = Probing::default();
        probing.something_changed();
        Self {
            id,
            model: Model::new(config, Time(0)),
            directory: Directory::default(),
            plugged: Vec::new(),
            probing,
            rereads: Rereads::default(),
            reread_raised: false,
            doubts: Doubts::default(),
            offer: None,
            under: None,
            held: None,
            undrained: false,
            away: false,
            dark_asleep: false,
            current: false,
            repeats: Repeats::default(),
            troubles: BTreeMap::new(),
            gives: None,
            gave_way: BTreeMap::new(),
            untested: None,
            aside: BTreeSet::new(),
            untold_fault: false,
        }
    }

    pub(super) fn lets_go(&mut self) {
        self.held = None;
        if self.under.is_some() {
            self.under = Some(Under::Left);
        }
    }

    pub(super) fn order(
        &self,
        change: &Command,
        describe: impl Fn(&M) -> Mode,
    ) -> Result<Order<M>, String>
    where
        M: Clone + PartialEq,
    {
        let native = |connector: ConnectorId, mode: Mode| {
            self.directory
                .mode(connector, mode, &describe)
                .ok_or_else(|| format!("{connector:?} no longer offers {mode:?}"))
        };
        let driven = |drive: &Drive| {
            native(drive.connector, drive.mode).map(|mode| (drive.connector, drive.crtc, mode))
        };
        match change {
            Command::Scan { .. } => Err("a look is no change".to_string()),
            Command::Reset { .. } => Ok(Order::Reset),
            Command::Enable {
                connector,
                crtc,
                mode,
                ..
            } => Ok(Order::Light {
                connector: *connector,
                crtc: *crtc,
                mode: native(*connector, *mode)?,
            }),
            Command::Disable { crtc, .. } => Ok(Order::Off { crtc: *crtc }),
            Command::Test { new, lowered, .. } => Ok(Order::Test {
                new: driven(new)?,
                lowered: driven(lowered)?,
            }),
        }
    }

    pub(super) fn sees(&mut self, picture: &Picture<M>, describe: impl Fn(&M) -> Mode) {
        let hopeless = hopeless(picture);
        self.plugged = monitors(picture)
            .into_iter()
            .zip(called(picture))
            .map(|((connector, monitor), (_, called))| Plugged {
                socket: self.id.socket(connector),
                monitor,
                called,
                modes: picture
                    .ports
                    .iter()
                    .find(|port| port.id == connector.0)
                    .and_then(|port| port.modes.as_ref())
                    .map(|modes| modes.iter().map(&describe).collect())
                    .unwrap_or_default(),
                hopeless: hopeless.contains(&connector),
            })
            .collect();
    }

    pub(super) fn lit_on(&self, crtc: CrtcId) -> Vec<InstanceId> {
        self.model
            .outputs()
            .iter()
            .filter(|(_, output)| matches!(output.hold, Hold::Lit { crtc: lit, .. } if lit == crtc))
            .map(|(id, _)| *id)
            .collect()
    }

    pub(super) fn troubled(&mut self, instance: InstanceId, mode: Mode, lit: &Result<(), Unlit>) {
        let outputs = self.model.outputs();
        self.troubles.retain(|known, _| outputs.contains_key(known));
        self.gave_way.retain(|known, _| outputs.contains_key(known));
        let Some(output) = outputs.get(&instance) else {
            return;
        };
        let best = output.rungs.first().or(output.modes.first()).copied();
        match lit {
            Ok(()) if best.is_none_or(|best| best == mode) => {
                self.troubles.remove(&instance);
                self.gave_way.remove(&instance);
            }
            Ok(()) => {}
            Err(Unlit::Failed(why) | Unlit::Refused(why)) => {
                let why: String = why.chars().take(control::WHY_CAP + 1).collect();
                self.troubles.insert(instance, why);
            }
        }
    }

    pub(super) fn cause(&self, instance: InstanceId) -> String {
        if let Some(why) = self.troubles.get(&instance) {
            return why.clone();
        }
        match self.model.outputs().get(&instance) {
            Some(output) if output.link == Link::Bad => LINK_BROKEN.to_owned(),
            Some(output)
                if output.stalls >= output.failures.max(output.link_failures)
                    && output.stalls > 0 =>
            {
                STALLED.to_owned()
            }
            _ => String::new(),
        }
    }

    pub(super) fn statuses(&self, asleep: bool) -> Vec<(Socket, control::MonitorStatus)> {
        let busy = self.model.in_flight().map(|flight| flight.instance);
        let mut held: Vec<CrtcId> = self
            .model
            .outputs()
            .values()
            .filter_map(|output| output.hold.crtc())
            .collect();
        held.extend(self.model.in_flight().map(|flight| flight.action.crtc()));
        let free_pipe = |connector: ConnectorId| {
            self.model.observed().is_none_or(|snapshot| {
                snapshot
                    .connectors
                    .iter()
                    .find(|report| report.id == connector)
                    .is_some_and(|report| {
                        report
                            .crtcs
                            .iter()
                            .any(|crtc| snapshot.crtcs.contains(crtc) && !held.contains(crtc))
                    })
            })
        };
        let away = self.away || asleep;
        let others_lit = |instance: InstanceId| {
            self.model.outputs().iter().any(|(other, output)| {
                *other != instance && matches!(output.hold, Hold::Lit { .. })
            })
        };
        let lit_now = |wanting: &InstanceId| {
            self.model
                .outputs()
                .get(wanting)
                .filter(|output| output.wanted() && matches!(output.hold, Hold::Lit { .. }))
                .map(|output| output.connector)
        };
        self.model
            .outputs()
            .iter()
            .filter(|(_, output)| output.wanted())
            .map(|(instance, output)| {
                let mut why = self.troubles.get(instance).cloned();
                let showing = match (output.phase, output.hold) {
                    (Phase::Suspended, _) if away => control::Showing::Away,
                    (Phase::Suspended, _) => control::Showing::Unsure,
                    (_, Hold::Nothing) if self.model.needs_reset() && self.model.standby() => {
                        control::Showing::Unsure
                    }
                    (_, Hold::Nothing) if self.model.standby() => control::Showing::Off,
                    _ if self.model.quarantined(*instance) => control::Showing::PutAside,
                    (Phase::Recovering, _) | (_, Hold::Unknown { .. }) => control::Showing::Unsure,
                    _ if busy == Some(*instance) => control::Showing::SettingUp,
                    (Phase::Initializing, _) => control::Showing::SettingUp,
                    (_, Hold::Lit { mode, .. }) => control::Showing::Lit(mode_seen(mode)),
                    _ if output.sought && others_lit(*instance) => control::Showing::NoRoom,
                    _ if output.failures > 0 || why.is_some() => control::Showing::Dark,
                    _ if output.modes.is_empty() => control::Showing::NoModes,
                    _ if free_pipe(output.connector) => control::Showing::SettingUp,
                    _ => control::Showing::NoPipe,
                };
                let aside = showing == control::Showing::PutAside;
                if aside {
                    why = Some(self.cause(*instance)).filter(|why| !why.is_empty());
                }
                if matches!(showing, control::Showing::Lit(_))
                    && let Some(new) = self.gave_way.get(instance).and_then(lit_now)
                {
                    why = Some(format!(
                        "it stepped down so that connector {} fits beside it",
                        new.0
                    ));
                }
                let status = control::MonitorStatus {
                    connector: output.connector.0,
                    other_card: None,
                    showing,
                    best: output
                        .rungs
                        .first()
                        .or(output.modes.first())
                        .copied()
                        .map(mode_seen),
                    failures: if aside {
                        output.tries()
                    } else {
                        output.failures
                    },
                    why,
                };
                (self.id.socket(output.connector), status)
            })
            .collect()
    }

    pub(super) fn puts_aside(&mut self) -> Vec<String> {
        let now: BTreeSet<InstanceId> = self
            .model
            .outputs()
            .keys()
            .copied()
            .filter(|instance| self.model.quarantined(*instance))
            .collect();
        let mut lines = Vec::new();
        for instance in now.difference(&self.aside) {
            if let Some(output) = self.model.outputs().get(instance) {
                let why = self.cause(*instance);
                lines.push(format!(
                    "connector {} is put aside after {} failed tries; it is tried again at the slow pace; last: {why}",
                    output.connector.0,
                    output.tries()
                ));
            }
        }
        for instance in self.aside.difference(&now) {
            lines.push(format!("{instance:?} is no longer put aside"));
        }
        self.aside = now;
        lines
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time(pub u64);

impl Time {
    pub fn after(self, millis: u64) -> Time {
        Time(self.0.saturating_add(millis))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnectorId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CrtcId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonitorId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InstanceId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScanId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drive {
    pub connector: ConnectorId,
    pub crtc: CrtcId,
    pub mode: Mode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub crtcs: Vec<CrtcId>,
    pub connectors: Vec<ConnectorReport>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Good,
    Bad,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectorReport {
    pub id: ConnectorId,
    pub crtcs: Vec<CrtcId>,
    pub monitor: Option<MonitorReport>,
    pub link: Link,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorReport {
    pub id: MonitorId,
    pub modes: Vec<Mode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Failed,
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Hotplug,
    Scanned {
        scan: ScanId,
        snapshot: Snapshot,
    },
    Completed {
        command: CommandId,
        instance: InstanceId,
        outcome: Outcome,
    },
    Reset {
        command: CommandId,
        outcome: Outcome,
    },
    Stalled {
        crtc: CrtcId,
    },
    Retry,
    Paused,
    Resumed,
    Sleeping,
    Woke,
    CardReplaced,
    Broken,
    Standby,
    Roused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Scan {
        scan: ScanId,
    },
    Reset {
        command: CommandId,
    },
    Enable {
        command: CommandId,
        instance: InstanceId,
        connector: ConnectorId,
        crtc: CrtcId,
        mode: Mode,
    },
    Disable {
        command: CommandId,
        instance: InstanceId,
        connector: ConnectorId,
        crtc: CrtcId,
    },
    Test {
        command: CommandId,
        instance: InstanceId,
        new: Drive,
        lowered: Drive,
    },
}

#[cfg(test)]
mod tests {
    use super::Time;

    #[test]
    fn after_adds_milliseconds() {
        assert_eq!(Time(1_000).after(250), Time(1_250));
    }

    #[test]
    fn after_stops_at_the_end_of_time() {
        assert_eq!(Time(u64::MAX - 1).after(5), Time(u64::MAX));
    }
}

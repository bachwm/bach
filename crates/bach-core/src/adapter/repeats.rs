use bach_model::{Event, Model, ScanId, Snapshot, Time};

const TOLD_AFTER: u64 = 50_000;
const CHECKED_EVERY: u64 = 10_000;
const WHOLE_EVERY: u64 = 30 * 60_000;

#[derive(Debug)]
struct Held {
    looks: u64,
    last: ScanId,
    found: Snapshot,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Looks {
    pub count: String,
    pub whole: String,
}

#[derive(Debug, Default)]
pub struct Repeats {
    written: Option<Snapshot>,
    held: Option<Held>,
    told: Option<Time>,
    checked: Option<Time>,
    model: Option<(Time, Model)>,
    lost: u64,
}

impl Repeats {
    pub fn lost(&mut self, lost: u64) {
        if self.lost != lost {
            self.lost = lost;
            self.written = None;
            self.model = None;
        }
    }

    pub fn holds(&mut self, event: &Event, now: Time) -> bool {
        let Event::Scanned { scan, snapshot } = event else {
            self.written = None;
            self.told = Some(now);
            return false;
        };
        if self.written.as_ref() != Some(snapshot) {
            self.written = Some(snapshot.clone());
            self.told = Some(now);
            return false;
        }
        let held = self.held.get_or_insert_with(|| Held {
            looks: 0,
            last: *scan,
            found: snapshot.clone(),
        });
        held.looks = held.looks.saturating_add(1);
        held.last = *scan;
        true
    }

    pub fn untold(&mut self) -> Option<Looks> {
        self.held.take().map(|held| {
            let looks = if held.looks == 1 { "look" } else { "looks" };
            let count = format!(
                "{} {looks} at the monitors found nothing new, the last {:?}",
                held.looks, held.last
            );
            let whole = format!("{count}: {:?}", held.found);
            Looks { count, whole }
        })
    }

    pub fn due(&mut self, now: Time) -> Option<Looks> {
        let past = |told: Time| now.0.saturating_sub(told.0) >= TOLD_AFTER;
        if self.held.is_none() || !self.told.is_none_or(past) {
            return None;
        }
        self.told = Some(now);
        self.untold()
    }

    pub fn checkpoint(&mut self, model: &Model, now: Time) -> bool {
        let past = |then: Time, span: u64| now.0.saturating_sub(then.0) >= span;
        if self.checked.is_some_and(|then| !past(then, CHECKED_EVERY)) {
            return false;
        }
        self.checked = Some(now);
        let known = self
            .model
            .as_ref()
            .is_some_and(|(then, known)| !past(*then, WHOLE_EVERY) && known.stands_as(model));
        if !known {
            self.model = Some((now, model.clone()));
        }
        !known
    }
}

#[cfg(test)]
mod tests {
    use bach_model::{Command, Config, ConnectorId, ConnectorReport, CrtcId, Link, Outcome};

    use super::*;

    fn found(scan: u64, ports: &[u32]) -> Event {
        Event::Scanned {
            scan: ScanId(scan),
            snapshot: Snapshot {
                crtcs: vec![CrtcId(1)],
                connectors: ports
                    .iter()
                    .map(|port| ConnectorReport {
                        id: ConnectorId(*port),
                        crtcs: vec![CrtcId(1)],
                        monitor: None,
                        link: Link::Good,
                    })
                    .collect(),
            },
        }
    }

    #[test]
    fn looks_that_find_the_same_are_counted_and_told_with_what_they_found() {
        let mut repeats = Repeats::default();
        assert!(!repeats.holds(&found(1, &[7]), Time(0)));
        assert_eq!(repeats.untold(), None);
        assert!(repeats.holds(&found(2, &[7]), Time(5_000)));
        assert!(repeats.holds(&found(3, &[7]), Time(10_000)));
        assert!(!repeats.holds(&found(4, &[7, 8]), Time(15_000)));
        let looks = repeats.untold().unwrap();
        assert_eq!(
            looks.count,
            "2 looks at the monitors found nothing new, the last ScanId(3)"
        );
        let Event::Scanned { snapshot, .. } = found(3, &[7]) else {
            unreachable!()
        };
        assert_eq!(looks.whole, format!("{}: {snapshot:?}", looks.count));
        assert!(repeats.holds(&found(5, &[7, 8]), Time(20_000)));
        assert_eq!(
            repeats.untold().unwrap().count,
            "1 look at the monitors found nothing new, the last ScanId(5)"
        );
        assert_eq!(repeats.due(Time(1_000_000)), None);
    }

    #[test]
    fn no_minute_with_answered_looks_goes_by_without_a_word() {
        for tick_first in [false, true] {
            let mut repeats = Repeats::default();
            assert!(!repeats.holds(&found(1, &[7]), Time(0)));
            let mut told = 0;
            let mut times = 0;
            for look in 1..=200 {
                let now = Time(look * 5_080);
                if !tick_first {
                    assert!(repeats.holds(&found(look + 1, &[7]), now));
                }
                if repeats.due(now).is_some() {
                    assert!(now.0 - told < 60_000, "{tick_first} {told} {now:?}");
                    told = now.0;
                    times += 1;
                }
                if tick_first {
                    assert!(repeats.holds(&found(look + 1, &[7]), now));
                }
                assert!(now.0 - told < 60_000, "{tick_first} {told} {now:?}");
            }
            assert_eq!(times, 20, "{tick_first}");
        }
    }

    fn turn(model: &mut Model, now: Time) -> Option<ScanId> {
        let mut sent = None;
        for command in model.reconcile(now) {
            match command {
                Command::Scan { scan } => sent = Some(scan),
                Command::Reset { command } => model.handle(
                    Event::Reset {
                        command,
                        outcome: Outcome::Done,
                    },
                    now,
                ),
                _ => {}
            }
        }
        sent
    }

    fn answered(model: &mut Model, scan: Option<ScanId>, now: Time) {
        if let Some(ScanId(scan)) = scan {
            model.handle(found(scan, &[]), now);
        }
    }

    #[test]
    fn a_look_that_stays_unanswered_brings_a_checkpoint_and_so_does_its_answer() {
        let mut repeats = Repeats::default();
        let config = Config {
            scan_timeout: 30_000,
            ..Config::default()
        };
        let mut model = Model::new(config, Time(0));
        for look in 0..12 {
            let now = Time(look * 5_000);
            let sent = turn(&mut model, now);
            answered(&mut model, sent, now);
            repeats.checkpoint(&model, now);
        }
        let stuck = turn(&mut model, Time(60_000));
        assert!(stuck.is_some());
        assert!(!repeats.checkpoint(&model, Time(60_000)));
        assert_eq!(turn(&mut model, Time(65_000)), None);
        assert!(!repeats.checkpoint(&model, Time(65_000)));
        assert_eq!(turn(&mut model, Time(70_000)), None);
        assert!(repeats.checkpoint(&model, Time(70_000)));
        assert_eq!(turn(&mut model, Time(80_000)), None);
        assert!(!repeats.checkpoint(&model, Time(80_000)));
        answered(&mut model, stuck, Time(81_000));
        let next = turn(&mut model, Time(81_000));
        assert!(next.is_some());
        assert!(repeats.checkpoint(&model, Time(90_000)));
        answered(&mut model, next, Time(90_000));
        assert!(!repeats.checkpoint(&model, Time(100_000)));
    }

    #[test]
    fn a_look_is_written_whole_when_it_differs_or_follows_something_else() {
        let mut repeats = Repeats::default();
        assert!(!repeats.holds(&found(1, &[7]), Time(0)));
        assert!(!repeats.holds(&found(2, &[7, 8]), Time(1)));
        assert!(repeats.holds(&found(3, &[7, 8]), Time(2)));
        assert!(!repeats.holds(&Event::Hotplug, Time(3)));
        assert!(!repeats.holds(&found(4, &[7, 8]), Time(4)));
        assert!(repeats.holds(&found(5, &[7, 8]), Time(5)));
    }

    #[test]
    fn after_a_lost_record_the_next_look_and_checkpoint_are_whole() {
        let mut repeats = Repeats::default();
        let model = Model::new(Config::default(), Time(0));
        assert!(!repeats.holds(&found(1, &[7]), Time(0)));
        assert!(repeats.checkpoint(&model, Time(0)));
        repeats.lost(0);
        assert!(repeats.holds(&found(2, &[7]), Time(5_000)));
        assert!(!repeats.checkpoint(&model, Time(10_000)));
        repeats.lost(3);
        assert!(!repeats.holds(&found(3, &[7]), Time(15_000)));
        assert!(repeats.checkpoint(&model, Time(20_000)));
        repeats.lost(3);
        assert!(repeats.holds(&found(4, &[7]), Time(25_000)));
        assert!(!repeats.checkpoint(&model, Time(30_000)));
    }

    #[test]
    fn a_checkpoint_is_whole_when_the_model_changed_and_every_half_hour() {
        let mut repeats = Repeats::default();
        let mut model = Model::new(Config::default(), Time(0));
        assert!(repeats.checkpoint(&model, Time(0)));
        model.handle(Event::Standby, Time(5_000));
        assert!(!repeats.checkpoint(&model, Time(9_999)));
        assert!(repeats.checkpoint(&model, Time(10_000)));
        for ten in 2..181 {
            assert!(!repeats.checkpoint(&model, Time(ten * 10_000)), "{ten}");
        }
        assert!(repeats.checkpoint(&model, Time(1_810_000)));
        assert!(!repeats.checkpoint(&model, Time(1_820_000)));
    }
}

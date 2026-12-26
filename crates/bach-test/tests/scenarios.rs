use bach_model::{
    Command, CommandId, Config, ConnectorId, CrtcId, Event, Hold, InstanceId, Mode, MonitorId,
    Outcome, ScanId, Snapshot, Time,
};
use bach_test::{Fake, Rig, sample};

mod room;

const NO_PROBLEMS: &[String] = &[];

fn settled(rig: &mut Rig) {
    let result = rig.settle();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(result, Ok(()));
}

fn changes_since(rig: &Rig, start: usize) -> Vec<&Command> {
    rig.sent
        .get(start..)
        .unwrap_or_default()
        .iter()
        .filter(|c| !matches!(c, Command::Scan { .. }))
        .collect()
}

fn scans_since(rig: &Rig, start: usize) -> usize {
    rig.sent
        .get(start..)
        .unwrap_or_default()
        .iter()
        .filter(|c| matches!(c, Command::Scan { .. }))
        .count()
}

#[test]
fn starting_without_monitors_stays_healthy() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), config);
    settled(&mut rig);
    for _ in 0..10 {
        rig.wait(config.rescan_every);
        rig.drain();
    }
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(rig.model.published().is_empty());
    assert!(rig.model.outputs().is_empty());
    assert!(matches!(
        changes_since(&rig, 0).as_slice(),
        [Command::Reset { .. }]
    ));
    assert!(scans_since(&rig, 0) >= 10);
}

#[test]
fn a_monitor_present_at_startup_is_lit_at_its_preferred_mode() {
    let mut fake = sample::fake(1, &[0b1]);
    assert!(fake.plug(ConnectorId(1), MonitorId(1)));
    let mut rig = Rig::new(fake, Config::default());
    settled(&mut rig);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(1));
    assert_eq!(published[0].monitor, MonitorId(1));
    assert_eq!(published[0].mode, sample::mode(2560, 1440));
    assert_eq!(published[0].x, 0);
}

#[test]
fn monitors_are_published_side_by_side() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let published = rig.model.published();
    assert_eq!(published.len(), 2);
    assert_eq!(published[0].connector, ConnectorId(1));
    assert_eq!(published[0].x, 0);
    assert_eq!(published[1].connector, ConnectorId(2));
    assert_eq!(published[1].x, 2560);
}

#[test]
fn nothing_is_lit_until_a_display_reset_works() {
    let config = Config::default();
    let mut fake = sample::fake(1, &[0b1]);
    assert!(fake.plug(ConnectorId(1), MonitorId(1)));
    fake.fail_next();
    fake.fail_next();
    let mut rig = Rig::new(fake, config);
    rig.drain();
    assert!(rig.model.needs_reset());
    assert!(rig.model.published().is_empty());

    rig.wait(config.first_backoff);
    rig.drain();
    assert!(rig.model.needs_reset());
    assert!(matches!(
        changes_since(&rig, 0).as_slice(),
        [Command::Reset { .. }, Command::Reset { .. }]
    ));

    settled(&mut rig);
    assert!(!rig.model.needs_reset());
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn screens_left_lit_by_the_previous_owner_are_switched_off_first() {
    let mut fake = sample::fake(1, &[0b1, 0b1]);
    assert!(fake.plug(ConnectorId(1), MonitorId(1)));
    fake.leave_lit(ConnectorId(2), CrtcId(0), sample::mode(1024, 768));
    let mut rig = Rig::new(fake, Config::default());
    settled(&mut rig);
    assert!(matches!(
        changes_since(&rig, 0).as_slice(),
        [Command::Reset { .. }, Command::Enable { .. }]
    ));
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(1));
}

#[test]
fn screens_that_start_dark_get_the_best_crtc_choice() {
    let mut fake = sample::fake(2, &[0b11, 0b01]);
    assert!(fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(fake.plug(ConnectorId(2), MonitorId(2)));
    let mut rig = Rig::new(fake, Config::default());
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 2);
    assert_eq!(rig.lit_as_many_as_possible(), Ok(()));
}

#[test]
fn more_monitors_than_crtcs_lights_as_many_as_possible() {
    let mut rig = Rig::new(sample::fake(1, &[0b1, 0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(1));
    assert_eq!(rig.lit_as_many_as_possible(), Ok(()));

    assert!(rig.fake.unplug(ConnectorId(1)));
    settled(&mut rig);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
}

#[test]
fn a_lost_connect_is_repaired_by_the_periodic_rescan() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    assert!(rig.model.published().is_empty());

    rig.fake.drop_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    assert!(rig.model.published().is_empty());

    rig.wait(config.rescan_every);
    rig.drain();
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].monitor, MonitorId(1));
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn a_burst_of_hotplugs_costs_one_scan() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11, 0b11]), Config::default());
    settled(&mut rig);
    let start = rig.sent.len();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    assert!(rig.fake.unplug(ConnectorId(2)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(3)));
    assert!(rig.fake.plug(ConnectorId(3), MonitorId(4)));
    rig.turn(rig.fake.pending());
    assert_eq!(scans_since(&rig, start), 1);
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 2);
}

#[test]
fn a_hotplug_during_a_scan_causes_another_scan() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    settled(&mut rig);
    let start = rig.sent.len();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    assert!(rig.model.scanning());
    assert!(rig.fake.unplug(ConnectorId(1)));
    rig.drain();
    assert_eq!(scans_since(&rig, start), 2);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
    assert!(rig.model.published().is_empty());
}

#[test]
fn a_repeated_answer_changes_nothing() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.fake.duplicate_next();
    rig.turn(1);
    rig.fake.duplicate_next();
    rig.turn(1);
    assert_eq!(rig.fake.pending(), 3);
    rig.drain();
    assert_eq!(rig.tally.stale, 2);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn reconnecting_gives_a_new_output_instance() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let first = rig.model.published()[0].instance;

    assert!(rig.fake.unplug(ConnectorId(1)));
    rig.turn(1);
    rig.turn(1);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let second = rig.model.published()[0].instance;
    assert_ne!(first, second);
}

#[test]
fn losing_every_monitor_keeps_the_model_running_and_they_come_back() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let before: Vec<_> = rig.model.published().iter().map(|p| p.instance).collect();
    assert_eq!(before.len(), 2);

    assert!(rig.fake.unplug(ConnectorId(1)));
    assert!(rig.fake.unplug(ConnectorId(2)));
    settled(&mut rig);
    assert!(rig.model.published().is_empty());
    assert!(rig.model.outputs().is_empty());
    assert!(rig.fake.driving().is_empty());

    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let after: Vec<_> = rig.model.published().iter().map(|p| p.instance).collect();
    assert_eq!(after.len(), 2);
    assert!(after.iter().all(|i| !before.contains(i)));
}

#[test]
fn a_monitor_swapped_on_a_connector_waits_for_the_old_one_to_switch_off() {
    let mut rig = Rig::new(sample::fake(2, &[0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let start = rig.sent.len();

    assert!(rig.fake.unplug(ConnectorId(1)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(2)));
    rig.drain();
    let changes = changes_since(&rig, start);
    assert!(matches!(
        changes.as_slice(),
        [Command::Disable { .. }, Command::Enable { .. }]
    ));
    settled(&mut rig);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].monitor, MonitorId(2));
}

#[test]
fn a_changed_preferred_mode_is_followed_on_the_same_crtc() {
    let mut rig = Rig::new(sample::fake(2, &[0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let before = rig.model.published()[0];
    let start = rig.sent.len();

    assert!(rig.fake.retune(MonitorId(1)));
    settled(&mut rig);
    let after = rig.model.published()[0];
    assert_eq!(after.instance, before.instance);
    assert_eq!(after.crtc, before.crtc);
    assert_eq!(after.mode, sample::mode(1920, 1080));
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [Command::Enable { .. }]
    ));
}

#[test]
fn a_failed_mode_change_keeps_the_screen_published_at_the_old_mode() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);

    assert!(rig.fake.retune(MonitorId(1)));
    rig.turn(1);
    rig.fake.fail_next();
    rig.drain();
    assert_eq!(rig.tally.failed, 1);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].mode, sample::mode(2560, 1440));

    settled(&mut rig);
    assert_eq!(rig.model.published()[0].mode, sample::mode(1920, 1080));
}

#[test]
fn a_mode_set_that_keeps_failing_backs_off_and_recovers() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    for _ in 0..6 {
        rig.fake.fail_next();
    }
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    let start = rig.sent.len();
    for _ in 0..40 {
        rig.drain();
        rig.wait(config.first_backoff);
    }
    let attempts = changes_since(&rig, start).len();
    assert_eq!(attempts, 5, "{attempts} attempts in four seconds");
    assert!(rig.model.published().is_empty());
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn a_failing_screen_does_not_hold_up_a_healthy_one() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b01, 0b10]), config);
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.fake.fail_next();
    rig.drain();
    assert_eq!(rig.tally.failed, 1);

    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 2);
}

#[test]
fn a_new_monitor_waits_while_the_old_one_cannot_be_switched_off() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b11]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    for _ in 0..3 {
        rig.fake.fail_next();
    }
    assert!(rig.fake.unplug(ConnectorId(1)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(2)));
    let start = rig.sent.len();
    for _ in 0..5 {
        rig.drain();
        rig.wait(config.first_backoff);
        assert!(rig.model.published().is_empty());
    }
    assert!(
        changes_since(&rig, start)
            .iter()
            .all(|c| matches!(c, Command::Disable { .. }))
    );
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].monitor, MonitorId(2));
}

#[test]
fn a_monitor_that_cannot_be_switched_off_does_not_hold_up_another_connector() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert!(rig.fake.unplug(ConnectorId(1)));
    rig.turn(1);
    rig.fake.fail_next();
    rig.drain();
    assert_eq!(rig.tally.failed, 1);
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
    assert!(
        rig.fake
            .driving()
            .values()
            .any(|(connector, _)| *connector == ConnectorId(1))
    );
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn only_the_answer_to_the_command_in_flight_counts() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.turn(1);
    let flight = *rig.model.in_flight().expect("a mode set is in flight");
    for outcome in [Outcome::Done, Outcome::Failed] {
        rig.inject(Event::Completed {
            command: CommandId(flight.command.0 - 1),
            instance: flight.instance,
            outcome,
        });
        rig.inject(Event::Completed {
            command: flight.command,
            instance: InstanceId(flight.instance.0 + 1),
            outcome,
        });
        rig.inject(Event::Reset {
            command: flight.command,
            outcome,
        });
    }
    assert_eq!(rig.tally.stale, 6);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(rig.model.published().is_empty());

    rig.drain();
    assert_eq!(rig.tally.stale, 6);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn only_the_answer_to_the_scan_in_flight_counts() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert!(rig.fake.unplug(ConnectorId(1)));
    rig.turn(1);
    assert!(rig.model.scanning());
    let Some(Command::Scan { scan }) = rig.sent.last().cloned() else {
        panic!("the last command is a scan");
    };
    rig.inject(Event::Scanned {
        scan: ScanId(scan.0 - 1),
        snapshot: Snapshot {
            crtcs: Vec::new(),
            connectors: Vec::new(),
        },
    });
    assert_eq!(rig.tally.stale, 1);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
    assert!(rig.model.published().is_empty());
}

#[test]
fn only_the_answer_to_the_reset_in_flight_counts() {
    let mut fake = sample::fake(1, &[0b1]);
    assert!(fake.plug(ConnectorId(1), MonitorId(1)));
    fake.fail_next();
    let mut rig = Rig::new(fake, Config::default());
    rig.drain();
    rig.wait(Config::default().first_backoff);
    let Some(Command::Reset { command }) = rig.sent.last().cloned() else {
        panic!("the last command is the second reset");
    };
    rig.inject(Event::Reset {
        command: CommandId(command.0 - 1),
        outcome: Outcome::Done,
    });
    rig.inject(Event::Completed {
        command,
        instance: InstanceId(1),
        outcome: Outcome::Done,
    });
    assert_eq!(rig.tally.stale, 2);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(rig.model.needs_reset());
    assert!(rig.model.published().is_empty());
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn nothing_new_is_sent_while_a_change_or_a_scan_is_unanswered() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b01, 0b10]), config);
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.turn(2);
    assert!(rig.model.scanning());
    let scanning = rig.sent.len();
    assert!(rig.fake.unplug(ConnectorId(2)));
    rig.turn(0);
    rig.wait(config.scan_timeout - 1);
    assert_eq!(rig.sent.len(), scanning);

    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.turn(1);
    assert!(rig.model.in_flight().is_some());
    let lighting = rig.sent.len();
    rig.turn(0);
    rig.wait(config.command_timeout - 1);
    assert_eq!(changes_since(&rig, lighting).len(), 0);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 2);
}

#[test]
fn a_monitor_waiting_for_its_connector_does_not_take_a_crtc_from_another() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b10]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(rig.model.published()[0].crtc, CrtcId(0));

    assert!(rig.fake.unplug(ConnectorId(1)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(2)));
    rig.turn(2);
    rig.fake.fail_next();
    rig.drain();
    assert_eq!(rig.tally.failed, 1);
    assert!(rig.model.published().is_empty());
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(3)));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
    assert_eq!(published[0].crtc, CrtcId(1));

    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 2);
}

#[test]
fn a_screen_that_never_lights_gives_its_crtc_to_a_healthy_one() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1, 0b1]), config);
    settled(&mut rig);
    rig.fake.refuse_lighting(ConnectorId(1));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    let start = rig.sent.len();
    rig.drain();
    assert_eq!(rig.tally.failed, 1);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));

    for _ in 0..3 {
        rig.wait(config.rescan_every);
        rig.drain();
    }
    assert_eq!(changes_since(&rig, start).len(), 2);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_screen_waiting_to_retry_keeps_a_crtc_only_it_can_use() {
    let mut rig = Rig::new(sample::fake(2, &[0b01, 0b11]), Config::default());
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.fake.fail_next();
    rig.drain();
    assert_eq!(rig.tally.failed, 1);

    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
    assert_eq!(published[0].crtc, CrtcId(1));

    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 2);
}

#[test]
fn the_model_asks_to_be_woken_for_a_retry_and_for_the_rescan() {
    let config = Config::default();
    let mut fake = sample::fake(1, &[0b1]);
    fake.fail_next();
    let mut rig = Rig::new(fake, config);
    rig.drain();
    assert_eq!(rig.model.wake_at(rig.now), Some(Time(config.first_backoff)));
    settled(&mut rig);
    let rescan = rig.model.wake_at(rig.now);
    assert!(rescan > Some(rig.now));
    assert!(rescan <= Some(rig.now.after(config.rescan_every)));

    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.fake.fail_next();
    rig.drain();
    assert_eq!(rig.tally.failed, 1);
    assert_eq!(
        rig.model.wake_at(rig.now),
        Some(rig.now.after(config.first_backoff))
    );
    rig.fake.fail_next();
    rig.wait(config.first_backoff);
    rig.drain();
    assert_eq!(rig.tally.failed, 2);
    assert_eq!(
        rig.model.wake_at(rig.now),
        Some(rig.now.after(2 * config.first_backoff))
    );
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn a_scan_that_never_answers_is_sent_again() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.fake.drop_next();
    let start = rig.sent.len();
    rig.turn(1);
    assert!(rig.model.scanning());
    assert_eq!(rig.fake.pending(), 0);
    assert_eq!(
        rig.model.wake_at(rig.now),
        Some(rig.now.after(config.scan_timeout))
    );

    rig.wait(config.scan_timeout - 1);
    assert_eq!(scans_since(&rig, start), 1);
    rig.wait(1);
    assert_eq!(scans_since(&rig, start), 2);
    assert_eq!(rig.tally.timed_out, 1);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_display_reset_and_a_scan_that_never_answer_are_sent_again() {
    let config = Config::default();
    let mut fake = sample::fake(1, &[0b1]);
    assert!(fake.plug(ConnectorId(1), MonitorId(1)));
    fake.drop_next();
    fake.drop_next();
    let mut rig = Rig::new(fake, config);
    rig.drain();
    assert_eq!(rig.fake.pending(), 0);
    assert!(rig.model.needs_reset());
    assert!(rig.model.published().is_empty());
    assert_eq!(
        rig.model.wake_at(rig.now),
        Some(rig.now.after(config.command_timeout))
    );

    rig.wait(config.command_timeout);
    assert_eq!(rig.tally.timed_out, 2);
    assert_eq!(changes_since(&rig, 0).len(), 1);
    rig.wait(config.first_backoff);
    assert!(matches!(
        changes_since(&rig, 0).as_slice(),
        [Command::Reset { .. }, Command::Reset { .. }]
    ));
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn a_mode_set_that_never_answers_is_switched_off_before_retrying() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.fake.drop_next();
    let start = rig.sent.len();
    rig.turn(1);
    rig.drain();
    assert_eq!(
        rig.model.wake_at(rig.now),
        Some(rig.now.after(config.command_timeout))
    );
    rig.wait(config.command_timeout);
    assert_eq!(rig.tally.timed_out, 1);
    assert!(rig.model.published().is_empty());
    assert_eq!(changes_since(&rig, start).len(), 1);
    rig.wait(config.first_backoff);
    let changes = changes_since(&rig, start);
    assert!(matches!(
        changes.as_slice(),
        [
            Command::Enable {
                crtc: CrtcId(0),
                ..
            },
            Command::Disable {
                crtc: CrtcId(0),
                ..
            }
        ]
    ));
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn a_switch_off_that_never_answers_keeps_its_crtc_until_one_is_confirmed() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1, 0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert!(rig.fake.unplug(ConnectorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.turn(2);
    rig.fake.stall_next();
    let start = rig.sent.len();
    rig.turn(1);
    assert_eq!(rig.fake.stalled(), 1);

    rig.wait(config.command_timeout);
    for _ in 0..20 {
        rig.drain();
        rig.wait(config.first_backoff);
    }
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(rig.model.published().is_empty());
    assert!(
        changes_since(&rig, start)
            .iter()
            .all(|c| matches!(c, Command::Disable { .. }))
    );

    rig.fake.release_stalled();
    settled(&mut rig);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
}

#[test]
fn a_mode_set_still_pending_in_the_kernel_keeps_its_crtc() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1, 0b1]), config);
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.fake.stall_next();
    rig.turn(1);
    assert_eq!(rig.fake.stalled(), 1);

    rig.wait(config.command_timeout);
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    for _ in 0..20 {
        rig.drain();
        rig.wait(config.first_backoff);
    }
    assert!(rig.model.published().is_empty());
    assert!(rig.fake.driving().is_empty());
    assert_eq!(rig.problems(), NO_PROBLEMS);

    let stale = rig.tally.stale;
    rig.fake.release_stalled();
    rig.drain();
    assert_eq!(rig.tally.stale, stale + 1);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn an_answer_that_comes_after_its_timeout_changes_nothing() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.turn(1);
    assert_eq!(rig.fake.pending(), 1);
    rig.wait(config.command_timeout);
    assert_eq!(rig.tally.timed_out, 1);
    rig.turn(1);
    assert_eq!(rig.tally.stale, 1);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(rig.model.published().is_empty());
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn a_screen_that_never_answers_backs_off_and_does_not_hold_up_the_others() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b01, 0b10]), config);
    settled(&mut rig);
    rig.fake.never_answer_lighting(ConnectorId(1));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    let start = rig.sent.len();
    for _ in 0..600 {
        rig.drain();
        rig.wait(config.first_backoff);
    }
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
    let stuck = changes_since(&rig, start)
        .into_iter()
        .filter(|c| {
            matches!(
                c,
                Command::Enable {
                    crtc: CrtcId(0),
                    ..
                } | Command::Disable {
                    crtc: CrtcId(0),
                    ..
                }
            )
        })
        .count();
    assert!(
        stuck <= 30,
        "{stuck} commands in a minute for the screen that never answers"
    );
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 2);
}

#[test]
fn six_screens_that_never_answer_do_not_starve_a_healthy_one() {
    let config = Config::default();
    let crtcs: Vec<CrtcId> = (0..7).map(CrtcId).collect();
    let ports = (0..7)
        .map(|n| (ConnectorId(n + 1), vec![CrtcId(n)]))
        .collect();
    let monitors = (0..7)
        .map(|n| {
            let modes = vec![sample::mode(1920, 1080), sample::mode(1280, 720)];
            (MonitorId(n + 1), modes)
        })
        .collect();
    let mut rig = Rig::new(Fake::new(crtcs, ports, monitors), config);
    settled(&mut rig);
    for n in 1..=6 {
        rig.fake.never_answer_lighting(ConnectorId(n));
    }
    for n in 1..=7 {
        assert!(rig.fake.plug(ConnectorId(n), MonitorId(n)));
    }
    let healthy = |rig: &Rig| {
        rig.model
            .published()
            .into_iter()
            .find(|p| p.connector == ConnectorId(7))
    };
    let within = 7 * config.command_timeout;
    let lit_by = |rig: &mut Rig, mode| {
        let deadline = rig.now.after(within);
        while healthy(rig).is_none_or(|p| p.mode != mode) {
            assert!(rig.now < deadline, "the healthy screen waited too long");
            rig.drain();
            rig.wait(config.first_backoff);
        }
    };
    lit_by(&mut rig, sample::mode(1920, 1080));

    for _ in 0..600 {
        rig.drain();
        rig.wait(config.first_backoff);
    }
    assert!(rig.fake.retune(MonitorId(7)));
    lit_by(&mut rig, sample::mode(1280, 720));
    assert_eq!(rig.model.published().len(), 1);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 7);
}

#[test]
fn a_screen_that_never_answers_gives_a_shared_crtc_to_a_healthy_one() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1, 0b1]), config);
    settled(&mut rig);
    rig.fake.never_answer_lighting(ConnectorId(1));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    let start = rig.sent.len();
    let deadline = rig.now.after(2 * config.command_timeout);
    while rig.model.published().is_empty() {
        assert!(rig.now < deadline, "the healthy screen waited too long");
        rig.drain();
        rig.wait(config.first_backoff);
    }
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [
            Command::Enable { .. },
            Command::Disable { .. },
            Command::Enable { .. }
        ]
    ));

    for _ in 0..100 {
        rig.drain();
        rig.wait(config.first_backoff);
    }
    assert_eq!(changes_since(&rig, start).len(), 3);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
}

#[test]
fn a_screen_deep_in_backoff_does_not_keep_a_crtc_from_one_that_is_ready() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1, 0b1]), config);
    settled(&mut rig);
    rig.fake.refuse_lighting(ConnectorId(1));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    let deadline = rig.now.after(config.rescan_every);
    while rig.tally.failed <= u64::from(config.quick_retries) {
        assert!(
            rig.now < deadline,
            "the quick retries never ran out: {:?} {:?}",
            rig.tally,
            rig.problems()
        );
        rig.drain();
        rig.wait(config.first_backoff);
    }
    let slow_retry = rig.model.wake_at(rig.now);
    assert!(slow_retry > Some(rig.now.after(config.rescan_every / 2)));

    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.turn(1);
    rig.fake.fail_next();
    let failed = rig.tally.failed;
    rig.drain();
    assert_eq!(rig.tally.failed, failed + 1);
    assert!(rig.model.published().is_empty());

    rig.wait(config.first_backoff);
    rig.drain();
    assert!(Some(rig.now) < slow_retry);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
    settled(&mut rig);
}

fn instances(rig: &Rig) -> Vec<InstanceId> {
    rig.model.published().iter().map(|p| p.instance).collect()
}

#[test]
fn a_vt_switch_away_sends_nothing_and_the_way_back_resets_and_relights() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let before = instances(&rig);
    assert_eq!(before.len(), 2);

    rig.fake.pause();
    rig.drain();
    let start = rig.sent.len();
    assert!(rig.model.published().is_empty());
    assert_eq!(rig.model.wake_at(rig.now), None);
    for _ in 0..3 {
        rig.wait(config.rescan_every);
    }
    assert_eq!(rig.sent.len(), start);

    rig.fake.resume();
    rig.turn(1);
    assert!(matches!(
        changes_since(&rig, start).first(),
        Some(Command::Reset { .. })
    ));
    assert_eq!(scans_since(&rig, start), 1);
    assert!(rig.model.published().is_empty());
    settled(&mut rig);
    assert_eq!(instances(&rig), before);
    assert_eq!(rig.tally.pauses, 1);
}

#[test]
fn a_monitor_swapped_while_switched_away_is_found_on_the_way_back() {
    let mut rig = Rig::new(sample::fake(1, &[0b1, 0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let before = instances(&rig);

    rig.fake.pause();
    rig.drain();
    assert!(rig.fake.unplug(ConnectorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.drain();
    assert!(rig.model.published().is_empty());

    settled(&mut rig);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
    assert_eq!(published[0].monitor, MonitorId(2));
    assert_ne!(instances(&rig), before);
}

#[test]
fn an_answer_from_before_a_vt_switch_changes_nothing() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    settled(&mut rig);
    rig.fake.stall_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    assert_eq!(rig.fake.stalled(), 1);

    rig.fake.pause();
    assert_eq!(rig.fake.pending(), 2);
    rig.fake.reorder(0, 1);
    let stale = rig.tally.stale;
    rig.drain();
    assert_eq!(rig.tally.stale, stale + 1);
    assert!(rig.model.published().is_empty());
    assert_eq!(rig.problems(), NO_PROBLEMS);

    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn a_failed_reset_after_a_vt_switch_keeps_the_screens_dark_until_one_works() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);

    rig.fake.pause();
    rig.drain();
    rig.fake.resume();
    rig.fake.fail_next();
    rig.drain();
    assert!(rig.model.published().is_empty());
    assert!(rig.model.needs_reset());
    assert_eq!(
        rig.model.wake_at(rig.now),
        Some(rig.now.after(config.first_backoff))
    );

    rig.wait(config.first_backoff);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_confirmed_reset_forgives_a_screen_that_was_backing_off() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    rig.fake.refuse_lighting(ConnectorId(1));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    let deadline = rig.now.after(config.rescan_every);
    while rig.tally.failed <= u64::from(config.quick_retries) {
        assert!(rig.now < deadline, "the quick retries never ran out");
        rig.drain();
        rig.wait(config.first_backoff);
    }
    let slow_retry = rig.model.wake_at(rig.now);
    assert!(slow_retry > Some(rig.now.after(config.rescan_every / 2)));

    rig.fake.pause();
    rig.drain();
    rig.fake.clear_faults();
    rig.fake.resume();
    rig.turn(1);
    rig.fake.fail_next();
    let failed = rig.tally.failed;
    rig.drain();
    assert_eq!(rig.tally.failed, failed + 1);
    assert_eq!(
        rig.model.wake_at(rig.now),
        Some(rig.now.after(config.first_backoff))
    );

    rig.wait(config.first_backoff);
    rig.drain();
    assert!(Some(rig.now) < slow_retry);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_resume_without_a_pause_forgets_what_was_in_flight_and_starts_over() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    settled(&mut rig);
    rig.fake.stall_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    assert_eq!(rig.fake.stalled(), 1);
    let start = rig.sent.len();

    rig.inject(Event::Resumed);
    rig.fake.release_stalled();
    let stale = rig.tally.stale;
    rig.turn(1);
    assert_eq!(rig.tally.stale, stale + 1);
    assert!(rig.model.published().is_empty());
    assert!(matches!(
        changes_since(&rig, start).first(),
        Some(Command::Reset { .. })
    ));
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn waking_up_after_the_dock_was_unplugged_during_sleep() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let start = rig.sent.len();

    rig.nap(true, |fake| {
        assert!(fake.unplug(ConnectorId(1)));
        assert!(fake.unplug(ConnectorId(2)));
        assert!(fake.plug(ConnectorId(1), MonitorId(3)));
    });
    assert!(rig.model.published().is_empty());
    assert_eq!(rig.model.wake_at(rig.now), None);
    assert_eq!(rig.sent.len(), start);
    rig.drain();

    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(matches!(
        changes_since(&rig, start).first(),
        Some(Command::Reset { .. })
    ));
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(1));
    assert_eq!(published[0].monitor, MonitorId(3));
    settled(&mut rig);
    assert_eq!(rig.tally.wakes, 1);
}

#[test]
fn waking_up_without_a_sleep_notice_still_resets_and_scans_before_lighting() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let before = instances(&rig);
    let start = rig.sent.len();

    rig.nap(false, |fake| {
        assert!(fake.unplug(ConnectorId(1)));
        assert!(fake.plug(ConnectorId(1), MonitorId(2)));
    });
    rig.turn(1);
    assert!(rig.model.published().is_empty());
    assert!(matches!(
        changes_since(&rig, start).first(),
        Some(Command::Reset { .. })
    ));
    assert_eq!(scans_since(&rig, start), 1);
    rig.drain();

    assert_eq!(rig.problems(), NO_PROBLEMS);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].monitor, MonitorId(2));
    assert_ne!(instances(&rig), before);
    settled(&mut rig);
}

#[test]
fn an_answer_from_before_sleep_cannot_get_past_the_gate() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    settled(&mut rig);
    rig.fake.stall_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    assert_eq!(rig.fake.stalled(), 1);

    rig.fake.announce_sleep();
    rig.drain();
    assert_eq!(rig.model.wake_at(rig.now), None);
    let stale = rig.tally.stale;
    rig.nap(false, |_| {});
    rig.turn(1);
    assert_eq!(rig.tally.stale, stale + 1);
    assert!(rig.model.published().is_empty());
    assert_eq!(rig.problems(), NO_PROBLEMS);

    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn a_lost_scan_after_a_wake_up_is_sent_again_before_anything_is_lit() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let start = rig.sent.len();

    rig.nap(true, |_| {});
    rig.fake.drop_next();
    rig.drain();
    assert_eq!(scans_since(&rig, start), 1);
    assert!(!rig.model.needs_reset());
    assert!(rig.model.published().is_empty());
    assert_eq!(changes_since(&rig, start).len(), 1);

    rig.wait(config.scan_timeout);
    rig.drain();
    assert_eq!(scans_since(&rig, start), 2);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_wake_up_while_switched_away_waits_for_the_way_back() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);

    rig.fake.pause();
    rig.drain();
    let start = rig.sent.len();
    rig.nap(true, |_| {});
    rig.drain();
    rig.wait(config.rescan_every);
    assert_eq!(rig.sent.len(), start);
    assert_eq!(rig.model.wake_at(rig.now), None);
    assert!(rig.model.published().is_empty());

    rig.fake.resume();
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(matches!(
        changes_since(&rig, start).first(),
        Some(Command::Reset { .. })
    ));
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_vt_switch_during_sleep_waits_for_the_wake_up() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);

    rig.fake.announce_sleep();
    rig.drain();
    let start = rig.sent.len();
    rig.inject(Event::Paused);
    rig.inject(Event::Resumed);
    rig.turn(0);
    assert_eq!(rig.sent.len(), start);
    assert_eq!(rig.model.wake_at(rig.now), None);

    rig.nap(false, |_| {});
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_second_switch_away_right_after_coming_back_keeps_the_gate_closed() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);

    rig.fake.pause();
    rig.fake.resume();
    rig.fake.pause();
    assert_eq!(rig.fake.pending(), 3);
    rig.drain();
    assert_eq!(rig.tally.pauses, 2);
    assert!(rig.fake.paused());
    assert_eq!(rig.model.wake_at(rig.now), None);
    assert!(rig.model.published().is_empty());
    let start = rig.sent.len();
    rig.wait(config.rescan_every);
    assert_eq!(rig.sent.len(), start);
    assert_eq!(rig.problems(), NO_PROBLEMS);

    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
}

#[test]
fn a_monitor_plugged_in_while_bach_runs_is_lit() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let first = rig.model.published()[0];
    let start = rig.sent.len();

    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let published = rig.model.published();
    assert_eq!(published.len(), 2);
    assert_eq!(published[0], first);
    assert_eq!(published[1].monitor, MonitorId(2));
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [Command::Enable {
            connector: ConnectorId(2),
            ..
        }]
    ));
}

#[test]
fn a_monitor_unplugged_while_it_is_being_lit_is_switched_off_afterwards() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.turn(1);
    let flight = *rig.model.in_flight().expect("a mode set is in flight");
    let start = rig.sent.len();

    assert!(rig.fake.unplug(ConnectorId(1)));
    settled(&mut rig);
    assert!(rig.model.published().is_empty());
    assert!(rig.model.outputs().is_empty());
    assert!(rig.fake.driving().is_empty());
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [Command::Disable { instance, .. }] if *instance == flight.instance
    ));
}

#[test]
fn a_monitor_unplugged_while_its_mode_changes_is_switched_off_afterwards() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert!(rig.fake.retune(MonitorId(1)));
    rig.turn(1);
    rig.turn(1);
    assert!(matches!(
        rig.model.in_flight().map(|f| f.action),
        Some(bach_model::Action::Enable { .. })
    ));

    assert!(rig.fake.unplug(ConnectorId(1)));
    settled(&mut rig);
    assert!(rig.model.published().is_empty());
    assert!(rig.model.outputs().is_empty());
    assert!(rig.fake.driving().is_empty());
}

#[test]
fn two_monitors_gone_at_once_are_switched_off_and_the_third_is_left_alone() {
    let mut rig = Rig::new(sample::fake(3, &[0b111, 0b111, 0b111]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    assert!(rig.fake.plug(ConnectorId(3), MonitorId(3)));
    settled(&mut rig);
    let kept = rig.model.published()[1];
    assert_eq!(kept.connector, ConnectorId(2));
    let start = rig.sent.len();

    assert!(rig.fake.unplug(ConnectorId(1)));
    assert!(rig.fake.unplug(ConnectorId(3)));
    rig.turn(rig.fake.pending());
    assert_eq!(scans_since(&rig, start), 1);
    settled(&mut rig);

    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].instance, kept.instance);
    assert_eq!(published[0].crtc, kept.crtc);
    assert_eq!(rig.model.outputs().len(), 1);
    let changes = changes_since(&rig, start);
    assert_eq!(changes.len(), 2);
    assert!(changes.iter().all(|c| matches!(
        c,
        Command::Disable { connector, .. } if *connector != ConnectorId(2)
    )));
    assert_eq!(rig.fake.driving().len(), 1);
}

#[test]
fn a_monitor_unplugged_before_its_lighting_finishes_is_switched_off_once_it_does() {
    let mut rig = Rig::new(sample::fake(2, &[0b11]), Config::default());
    settled(&mut rig);
    rig.fake.stall_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.turn(1);
    let flight = *rig.model.in_flight().expect("a mode set is in flight");
    assert_eq!(rig.fake.stalled(), 1);
    let start = rig.sent.len();

    assert!(rig.fake.unplug(ConnectorId(1)));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(scans_since(&rig, start), 1);
    assert!(changes_since(&rig, start).is_empty());
    assert_eq!(rig.model.in_flight(), Some(&flight));
    assert!(rig.model.published().is_empty());

    rig.fake.release_stalled();
    settled(&mut rig);
    assert!(rig.model.outputs().is_empty());
    assert!(rig.fake.driving().is_empty());
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [Command::Disable { instance, .. }] if *instance == flight.instance
    ));
}

#[test]
fn a_monitor_unplugged_before_its_mode_change_finishes_is_switched_off_once_it_does() {
    let mut rig = Rig::new(sample::fake(2, &[0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let lit = rig.model.published()[0];
    rig.fake.stall_next();
    assert!(rig.fake.retune(MonitorId(1)));
    rig.turn(1);
    rig.turn(1);
    let flight = *rig.model.in_flight().expect("a mode change is in flight");
    assert_eq!(flight.instance, lit.instance);
    assert_eq!(rig.fake.stalled(), 1);
    let start = rig.sent.len();

    assert!(rig.fake.unplug(ConnectorId(1)));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(scans_since(&rig, start), 1);
    assert!(changes_since(&rig, start).is_empty());
    assert_eq!(rig.model.in_flight(), Some(&flight));
    assert!(rig.model.published().is_empty());

    rig.fake.release_stalled();
    settled(&mut rig);
    assert!(rig.model.outputs().is_empty());
    assert!(rig.fake.driving().is_empty());
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [Command::Disable { instance, crtc, .. }] if *instance == lit.instance && *crtc == lit.crtc
    ));
}

fn enables_since(rig: &Rig, start: usize) -> Vec<(ConnectorId, CrtcId)> {
    changes_since(rig, start)
        .into_iter()
        .filter_map(|c| match c {
            Command::Enable {
                connector, crtc, ..
            } => Some((*connector, *crtc)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_broken_link_is_relit_in_place_and_the_other_screen_is_left_alone() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let before = rig.model.published();
    let start = rig.sent.len();

    assert!(rig.fake.break_link(ConnectorId(1)));
    settled(&mut rig);
    assert!(!rig.fake.link_broken(ConnectorId(1)));
    assert_eq!(rig.model.published(), before);
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [Command::Enable { instance, connector: ConnectorId(1), crtc, mode, .. }]
            if *instance == before[0].instance && *crtc == before[0].crtc && *mode == before[0].mode
    ));
}

fn relit_at(rig: &mut Rig, millis: u64) -> Vec<Time> {
    let mut times = Vec::new();
    let sent = rig.sent.len();
    rig.drain();
    if !enables_since(rig, sent).is_empty() {
        times.push(rig.now);
    }
    let until = rig.now.after(millis);
    while rig.now < until {
        let Some(wake) = rig.model.wake_at(rig.now) else {
            break;
        };
        rig.now = wake.max(rig.now.after(1));
        let sent = rig.sent.len();
        rig.turn(0);
        rig.drain();
        if !enables_since(rig, sent).is_empty() {
            times.push(rig.now);
        }
    }
    times
}

#[test]
fn a_link_that_stays_broken_is_relit_less_and_less_often() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let start = rig.sent.len();

    rig.fake.keep_link_broken(ConnectorId(1));
    assert!(rig.fake.break_link(ConnectorId(1)));
    let times = relit_at(&mut rig, 10 * config.rescan_every);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(
        enables_since(&rig, start)
            .iter()
            .all(|(k, _)| *k == ConnectorId(1))
    );
    let gaps: Vec<u64> = times.windows(2).map(|w| w[1].0 - w[0].0).collect();
    assert!(gaps.len() >= usize::try_from(config.quick_retries).unwrap());
    assert!(gaps.windows(2).all(|w| w[1] >= w[0]), "{gaps:?}");
    assert!(gaps.iter().all(|g| *g >= config.first_backoff));
    assert!(gaps.iter().rev().take(3).all(|g| *g >= config.rescan_every));

    settled(&mut rig);
    assert!(!rig.fake.link_broken(ConnectorId(1)));
    assert_eq!(rig.model.published().len(), 2);

    rig.fake.keep_link_broken(ConnectorId(1));
    assert!(rig.fake.break_link(ConnectorId(1)));
    let again = relit_at(&mut rig, config.first_backoff * 4);
    let gaps: Vec<u64> = again.windows(2).map(|w| w[1].0 - w[0].0).collect();
    assert_eq!(gaps.first(), Some(&config.first_backoff), "{gaps:?}");
}

#[test]
fn a_broken_link_seen_by_a_scan_sent_before_the_relight_is_not_relit_again() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let start = rig.sent.len();

    rig.fake.duplicate_next();
    assert!(rig.fake.break_link(ConnectorId(1)));
    rig.turn(1);
    rig.turn(1);
    rig.turn(1);
    assert_eq!(scans_since(&rig, start), 2);
    assert_eq!(enables_since(&rig, start).len(), 1);
    assert!(matches!(
        rig.fake.pending_events().as_slice(),
        [Event::Scanned { .. }, Event::Completed { .. }]
    ));
    rig.fake.reorder(0, 1);
    settled(&mut rig);
    assert_eq!(enables_since(&rig, start).len(), 1);
    assert!(!rig.fake.link_broken(ConnectorId(1)));
}

#[test]
fn a_relight_that_fails_keeps_the_slow_pace_of_a_link_that_stays_broken() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.fake.keep_link_broken(ConnectorId(1));
    assert!(rig.fake.break_link(ConnectorId(1)));
    let slow = relit_at(&mut rig, 4 * config.rescan_every);
    let last = slow.windows(2).last().map(|w| w[1].0 - w[0].0);
    assert_eq!(last, Some(config.rescan_every));

    rig.fake.fail_next();
    let after = relit_at(&mut rig, 3 * config.rescan_every);
    let gaps: Vec<u64> = after.windows(2).map(|w| w[1].0 - w[0].0).collect();
    assert!(!gaps.is_empty());
    assert!(gaps.iter().all(|g| *g >= config.rescan_every), "{gaps:?}");
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn a_replaced_card_is_reset_and_every_monitor_is_lit_again() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    assert_eq!(rig.fake.driving().len(), 2);
    let start = rig.sent.len();

    rig.fake.replace_card();
    assert!(rig.fake.driving().is_empty());
    rig.turn(1);
    assert!(rig.model.published().is_empty());
    rig.drain();

    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(matches!(
        changes_since(&rig, start).first(),
        Some(Command::Reset { .. })
    ));
    assert_eq!(rig.fake.driving().len(), 2);
    assert_eq!(rig.model.published().len(), 2);
    assert_eq!(rig.tally.replacements, 1);
    settled(&mut rig);
}

#[test]
fn an_answer_from_the_old_card_changes_nothing() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    settled(&mut rig);
    rig.fake.stall_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    assert_eq!(rig.fake.stalled(), 1);

    rig.fake.replace_card();
    let stale = rig.tally.stale;
    rig.turn(2);
    assert_eq!(rig.tally.stale, stale + 1);
    assert!(rig.model.published().is_empty());
    assert_eq!(rig.problems(), NO_PROBLEMS);

    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
    assert_eq!(rig.fake.driving().len(), 1);
}

#[test]
fn a_card_replaced_while_switched_away_waits_for_the_way_back() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.fake.pause();
    rig.drain();
    let start = rig.sent.len();

    rig.fake.replace_card();
    rig.drain();
    assert_eq!(rig.sent.len(), start);
    assert_eq!(rig.model.wake_at(rig.now), None);

    rig.fake.resume();
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.fake.driving().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_card_replaced_with_the_same_numbers_gives_fresh_outputs() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let old: Vec<InstanceId> = rig.model.outputs().keys().copied().collect();
    assert_eq!(old.len(), 1);

    rig.fake.replace_card();
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let new: Vec<InstanceId> = rig.model.outputs().keys().copied().collect();
    assert_eq!(new.len(), 1);
    assert_ne!(new, old);
    assert_eq!(rig.fake.driving().len(), 1);
    settled(&mut rig);
}

fn at(width: u32, height: u32, hz: u32) -> Mode {
    Mode {
        width,
        height,
        refresh_mhz: hz * 1_000,
    }
}

fn load(mode: Mode) -> u64 {
    u64::from(mode.width) * u64::from(mode.height) * u64::from(mode.refresh_mhz)
}

fn big() -> Vec<Mode> {
    vec![
        at(3840, 2160, 60),
        at(3840, 2160, 30),
        at(2560, 1440, 60),
        at(1920, 1080, 60),
    ]
}

fn small() -> Vec<Mode> {
    vec![at(1920, 1080, 60), at(1280, 720, 60)]
}

fn short_of_room(room: u64) -> Rig {
    let mut fake = Fake::new(
        vec![CrtcId(0), CrtcId(1)],
        vec![
            (ConnectorId(1), vec![CrtcId(0), CrtcId(1)]),
            (ConnectorId(2), vec![CrtcId(0), CrtcId(1)]),
        ],
        vec![(MonitorId(1), big()), (MonitorId(2), small())],
    );
    fake.give_room(Some(room));
    let mut rig = Rig::new(fake, Config::default());
    settled(&mut rig);
    rig
}

fn asked_for(rig: &Rig, start: usize) -> Vec<Mode> {
    changes_since(rig, start)
        .into_iter()
        .filter_map(|command| match command {
            Command::Enable { mode, .. } => Some(*mode),
            _ => None,
        })
        .collect()
}

fn shown(rig: &Rig, connector: ConnectorId) -> Option<Mode> {
    rig.model
        .published()
        .iter()
        .find(|p| p.connector == connector)
        .map(|p| p.mode)
}

#[test]
fn a_screen_whose_first_mode_does_not_fit_is_lit_at_the_next_one_without_waiting() {
    let mut rig = short_of_room(load(at(3840, 2160, 30)));
    let (start, before) = (rig.sent.len(), rig.now);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    assert_eq!(rig.now, before);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.tally.refused, 1);
    assert_eq!(rig.tally.failed, 0);
    assert_eq!(
        asked_for(&rig, start),
        [at(3840, 2160, 60), at(3840, 2160, 30)]
    );
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
    settled(&mut rig);
    assert_eq!(asked_for(&rig, start).len(), 2);
}

#[test]
fn the_refresh_rate_goes_down_before_the_size_of_the_picture() {
    let mut rig = short_of_room(load(at(2560, 1440, 60)));
    let start = rig.sent.len();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(
        asked_for(&rig, start),
        [at(3840, 2160, 60), at(3840, 2160, 30), at(2560, 1440, 60)]
    );
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));
}

#[test]
fn a_screen_that_fits_at_no_mode_stays_dark_and_is_tried_from_the_top_again_later() {
    let config = Config::default();
    let mut rig = short_of_room(0);
    let start = rig.sent.len();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    assert_eq!(asked_for(&rig, start), big());
    assert_eq!(rig.tally.refused, 4);
    assert_eq!(rig.tally.failed, 0);
    assert!(rig.model.published().is_empty());

    rig.wait(config.rescan_every - 1);
    rig.drain();
    assert_eq!(asked_for(&rig, start).len(), 4);
    rig.wait(1);
    rig.drain();
    assert_eq!(asked_for(&rig, start), [big(), big()].concat());
    assert!(rig.model.published().is_empty());
    assert_eq!(rig.problems(), NO_PROBLEMS);

    rig.fake.give_room(None);
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 60)));
    assert_eq!(asked_for(&rig, start).len(), 9);
}

#[test]
fn a_new_screen_that_does_not_fit_steps_down_and_leaves_the_lit_one_alone() {
    let mut rig = short_of_room(load(at(1920, 1080, 60)) + load(at(2560, 1440, 60)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let start = rig.sent.len();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(
        asked_for(&rig, start),
        [at(3840, 2160, 60), at(3840, 2160, 30), at(2560, 1440, 60)]
    );
    assert_eq!(changes_since(&rig, start).len(), 3);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));
    assert_eq!(shown(&rig, ConnectorId(2)), Some(at(1920, 1080, 60)));
}

#[test]
fn a_screen_that_stepped_down_goes_back_up_when_another_goes_dark() {
    let mut rig = short_of_room(load(at(1920, 1080, 60)) + load(at(2560, 1440, 60)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));

    let start = rig.sent.len();
    assert!(rig.fake.unplug(ConnectorId(2)));
    settled(&mut rig);
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [
            Command::Disable { .. },
            Command::Enable { .. },
            Command::Enable { .. }
        ]
    ));
    assert_eq!(
        asked_for(&rig, start),
        [at(3840, 2160, 60), at(3840, 2160, 30)]
    );
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
}

#[test]
fn a_screen_that_stepped_down_is_left_alone_while_nothing_else_changes() {
    let config = Config::default();
    let mut rig = short_of_room(load(at(2560, 1440, 60)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let start = rig.sent.len();
    for _ in 0..10 {
        rig.wait(config.rescan_every);
        rig.drain();
    }
    assert!(changes_since(&rig, start).is_empty());
    assert!(scans_since(&rig, start) >= 10);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));
}

#[test]
fn a_new_list_of_modes_is_tried_from_its_top() {
    let mut rig = short_of_room(load(at(2560, 1440, 60)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));

    let start = rig.sent.len();
    assert!(rig.fake.retune(MonitorId(1)));
    settled(&mut rig);
    assert_eq!(asked_for(&rig, start), [at(3840, 2160, 30)]);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));
    assert_eq!(
        rig.fake.driving().get(&CrtcId(0)),
        Some(&(ConnectorId(1), at(2560, 1440, 60)))
    );
}

#[test]
fn a_screen_that_stepped_down_tries_again_when_another_changes_its_mode() {
    let mut fake = Fake::new(
        vec![CrtcId(0), CrtcId(1)],
        vec![
            (ConnectorId(1), vec![CrtcId(0), CrtcId(1)]),
            (ConnectorId(2), vec![CrtcId(0), CrtcId(1)]),
        ],
        vec![
            (MonitorId(1), big()),
            (MonitorId(2), vec![at(2560, 1440, 60), at(1920, 1080, 60)]),
        ],
    );
    fake.give_room(Some(2 * load(at(2560, 1440, 60))));
    let mut rig = Rig::new(fake, Config::default());
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));

    let start = rig.sent.len();
    assert!(rig.fake.retune(MonitorId(2)));
    settled(&mut rig);
    assert_eq!(
        asked_for(&rig, start),
        [at(1920, 1080, 60), at(3840, 2160, 60), at(3840, 2160, 30)]
    );
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, ConnectorId(2)), Some(at(1920, 1080, 60)));
}

#[test]
fn a_broken_link_whose_mode_no_longer_fits_is_set_up_at_a_lower_one() {
    let mut rig = short_of_room(load(at(3840, 2160, 60)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 60)));

    rig.fake.give_room(Some(load(at(3840, 2160, 30))));
    let start = rig.sent.len();
    assert!(rig.fake.break_link(ConnectorId(1)));
    settled(&mut rig);
    assert_eq!(
        asked_for(&rig, start),
        [at(3840, 2160, 60), at(3840, 2160, 30), at(3840, 2160, 60)]
    );
    assert_eq!(changes_since(&rig, start).len(), 3);
    assert_eq!(rig.tally.refused, 2);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
}

#[test]
fn a_refusal_whose_answer_is_lost_is_asked_again() {
    let mut rig = short_of_room(load(at(3840, 2160, 30)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.fake.drop_next();
    rig.turn(1);
    assert_eq!(rig.tally.refused, 0);
    settled(&mut rig);
    assert_eq!(rig.tally.timed_out, 1);
    assert_eq!(rig.tally.refused, 1);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
}

#[test]
fn after_a_vt_switch_a_screen_that_had_stepped_down_starts_from_the_top() {
    let mut rig = short_of_room(load(at(1920, 1080, 60)) + load(at(2560, 1440, 60)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));

    rig.fake.pause();
    rig.drain();
    assert!(rig.fake.unplug(ConnectorId(2)));
    let start = rig.sent.len();
    rig.fake.resume();
    settled(&mut rig);
    assert_eq!(
        asked_for(&rig, start),
        [at(3840, 2160, 60), at(3840, 2160, 30)]
    );
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
}

#[test]
fn a_refusal_of_a_mode_the_new_list_no_longer_starts_with_skips_no_rung() {
    let mut rig = short_of_room(load(at(3840, 2160, 30)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    assert!(rig.fake.retune(MonitorId(1)));
    rig.fake.reorder(0, 1);
    assert!(matches!(
        rig.fake.pending_events().as_slice(),
        [Event::Hotplug, Event::Scanned { .. }]
    ));
    let start = rig.sent.len();
    rig.turn(2);
    assert_eq!(asked_for(&rig, start), [at(3840, 2160, 60)]);
    assert!(matches!(
        rig.fake.pending_events().as_slice(),
        [
            Event::Scanned { .. },
            Event::Completed {
                outcome: Outcome::Refused,
                ..
            }
        ]
    ));
    settled(&mut rig);
    assert_eq!(
        asked_for(&rig, start),
        [at(3840, 2160, 60), at(3840, 2160, 30)]
    );
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
}

#[test]
fn a_refusal_that_a_look_with_something_new_overtook_counts_for_nothing() {
    let mut rig = short_of_room(load(at(3840, 2160, 30)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.fake.reorder(0, 1);
    assert!(matches!(
        rig.fake.pending_events().as_slice(),
        [Event::Hotplug, Event::Scanned { .. }]
    ));
    let start = rig.sent.len();
    rig.turn(2);
    assert_eq!(asked_for(&rig, start), [at(3840, 2160, 60)]);
    assert!(matches!(
        rig.fake.pending_events().as_slice(),
        [
            Event::Scanned { .. },
            Event::Completed {
                outcome: Outcome::Refused,
                ..
            }
        ]
    ));
    rig.fake.give_room(None);
    settled(&mut rig);
    assert_eq!(
        asked_for(&rig, start),
        [at(3840, 2160, 60), at(1920, 1080, 60), at(3840, 2160, 60)]
    );
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 60)));
    assert_eq!(shown(&rig, ConnectorId(2)), Some(at(1920, 1080, 60)));
    assert_eq!(rig.tally.refused, 1);
}

#[test]
fn a_refusal_after_one_that_was_overtaken_counts_again() {
    let mut rig = short_of_room(load(at(3840, 2160, 30)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.fake.reorder(0, 1);
    let start = rig.sent.len();
    rig.turn(2);
    assert_eq!(asked_for(&rig, start), [at(3840, 2160, 60)]);
    settled(&mut rig);
    assert_eq!(
        asked_for(&rig, start),
        [
            at(3840, 2160, 60),
            at(1920, 1080, 60),
            at(3840, 2160, 60),
            at(3840, 2160, 30),
            at(2560, 1440, 60),
            at(1920, 1080, 60)
        ]
    );
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, ConnectorId(2)), Some(at(1920, 1080, 60)));
}

#[test]
fn a_look_that_saw_nothing_new_while_a_refusal_is_on_its_way_changes_nothing() {
    let mut rig = short_of_room(load(at(3840, 2160, 30)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.inject(Event::Hotplug);
    let start = rig.sent.len();
    rig.turn(1);
    assert_eq!(asked_for(&rig, start), [at(3840, 2160, 60)]);
    assert!(matches!(
        rig.fake.pending_events().as_slice(),
        [
            Event::Scanned { .. },
            Event::Completed {
                outcome: Outcome::Refused,
                ..
            }
        ]
    ));
    settled(&mut rig);
    assert_eq!(
        asked_for(&rig, start),
        [at(3840, 2160, 60), at(3840, 2160, 30)]
    );
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
}

#[test]
fn a_look_that_saw_nothing_new_right_after_a_refusal_does_not_bring_the_refused_mode_back() {
    let mut rig = short_of_room(load(at(3840, 2160, 30)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.turn(1);
    rig.inject(Event::Hotplug);
    let start = rig.sent.len();
    rig.turn(1);
    rig.fake.reorder(0, 1);
    assert!(matches!(
        rig.fake.pending_events().as_slice(),
        [
            Event::Completed {
                outcome: Outcome::Refused,
                ..
            },
            Event::Scanned { .. }
        ]
    ));
    rig.turn(2);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(
        asked_for(&rig, start),
        [at(3840, 2160, 60), at(3840, 2160, 30)]
    );
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
}

#[test]
fn a_long_list_whose_only_mode_that_fits_sits_in_the_middle_is_lit_at_it() {
    let mut modes: Vec<Mode> = (0..15).map(|n| at(3840, 2160, 74 - n)).collect();
    modes.push(at(1920, 1080, 30));
    modes.push(at(1280, 720, 120));
    let mut fake = Fake::new(
        vec![CrtcId(0)],
        vec![(ConnectorId(1), vec![CrtcId(0)])],
        vec![(MonitorId(1), modes.clone())],
    );
    fake.give_room(Some(load(at(1920, 1080, 30))));
    let mut rig = Rig::new(fake, Config::default());
    settled(&mut rig);
    let start = rig.sent.len();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(asked_for(&rig, start), modes[..16]);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(1920, 1080, 30)));
}

#[test]
fn a_screen_whose_lighting_is_still_under_way_keeps_its_room_from_another() {
    let config = Config::default();
    let mut rig = short_of_room(load(at(1920, 1080, 60)));
    rig.fake.stall_next();
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.drain();
    assert_eq!(rig.fake.stalled(), 1);
    assert!(!rig.fake.fits(ConnectorId(1), at(1920, 1080, 60)));
    rig.wait(config.command_timeout);

    let start = rig.sent.len();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let asked: Vec<Mode> = changes_since(&rig, start)
        .into_iter()
        .filter_map(|command| match command {
            Command::Enable {
                connector, mode, ..
            } if *connector == ConnectorId(1) => Some(*mode),
            _ => None,
        })
        .collect();
    assert_eq!(asked, big());
    assert!(rig.fake.driving().is_empty());

    rig.fake.release_stalled();
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let lit: Vec<(ConnectorId, Mode)> = rig.fake.driving().values().copied().collect();
    assert_eq!(lit, [(ConnectorId(2), at(1920, 1080, 60))]);
}

#[test]
fn a_screen_whose_change_to_a_lower_mode_is_still_under_way_keeps_the_room_it_has() {
    let config = Config::default();
    let mut rig = short_of_room(load(at(3840, 2160, 60)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 60)));

    rig.fake.stall_next();
    assert!(rig.fake.retune(MonitorId(1)));
    rig.drain();
    assert_eq!(rig.fake.stalled(), 1);
    assert!(rig.fake.fits(ConnectorId(1), at(3840, 2160, 30)));
    assert!(!rig.fake.fits(ConnectorId(2), at(1280, 720, 60)));
    rig.wait(config.command_timeout);

    let start = rig.sent.len();
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let asked: Vec<Mode> = changes_since(&rig, start)
        .into_iter()
        .filter_map(|command| match command {
            Command::Enable {
                connector, mode, ..
            } if *connector == ConnectorId(2) => Some(*mode),
            _ => None,
        })
        .collect();
    assert_eq!(asked, small());
    let lit: Vec<(ConnectorId, Mode)> = rig.fake.driving().values().copied().collect();
    assert_eq!(lit, [(ConnectorId(1), at(3840, 2160, 60))]);

    rig.fake.release_stalled();
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, ConnectorId(2)), Some(at(1920, 1080, 60)));
}

#[test]
fn a_reset_the_display_refuses_counts_as_failed() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);

    rig.fake.pause();
    rig.drain();
    rig.fake.resume();
    rig.fake.fail_next();
    let start = rig.sent.len();
    rig.turn(1);
    let [Command::Reset { command }] = changes_since(&rig, start)[..] else {
        panic!("one reset is sent: {:?}", changes_since(&rig, start));
    };
    rig.inject(Event::Reset {
        command: *command,
        outcome: Outcome::Refused,
    });
    rig.drain();
    assert_eq!(rig.tally.stale, 1);
    assert_eq!(changes_since(&rig, start).len(), 1);
    assert!(rig.model.published().is_empty());
    assert!(rig.model.needs_reset());
    assert_eq!(
        rig.model.wake_at(rig.now),
        Some(rig.now.after(config.first_backoff))
    );

    rig.wait(config.first_backoff);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_switch_off_the_display_refuses_counts_as_failed() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);

    assert!(rig.fake.unplug(ConnectorId(1)));
    rig.turn(1);
    rig.fake.fail_next();
    rig.fake.drop_next();
    let start = rig.sent.len();
    rig.turn(1);
    let [
        Command::Disable {
            command, instance, ..
        },
    ] = changes_since(&rig, start)[..]
    else {
        panic!("one switch-off is sent: {:?}", changes_since(&rig, start));
    };
    let (command, instance) = (*command, *instance);
    rig.inject(Event::Completed {
        command,
        instance,
        outcome: Outcome::Refused,
    });
    rig.turn(0);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(changes_since(&rig, start).len(), 1);
    assert!(
        rig.model
            .outputs()
            .get(&instance)
            .is_some_and(|output| output.hold != Hold::Nothing)
    );
    assert_eq!(
        rig.model.wake_at(rig.now),
        Some(rig.now.after(config.first_backoff))
    );

    rig.wait(config.first_backoff);
    rig.drain();
    assert_eq!(changes_since(&rig, start).len(), 2);
    settled(&mut rig);
    assert!(rig.model.outputs().is_empty());
    assert!(rig.fake.driving().is_empty());
}

#[test]
fn a_look_that_sees_something_new_sends_a_screen_that_stepped_down_back_to_the_top() {
    let mut rig = short_of_room(load(at(2560, 1440, 60)));
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));

    rig.fake.give_room(None);
    let start = rig.sent.len();
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    assert!(asked_for(&rig, start).contains(&at(3840, 2160, 60)));
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 60)));
    assert_eq!(shown(&rig, ConnectorId(2)), Some(at(1920, 1080, 60)));
}

fn stepped_down_beside_a_screen_that_was_served_last() -> Rig {
    let config = Config::default();
    let mut rig = short_of_room(load(at(1920, 1080, 60)) + load(at(2560, 1440, 60)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));

    rig.fake.keep_link_broken(ConnectorId(2));
    assert!(rig.fake.break_link(ConnectorId(2)));
    for _ in 0..4 {
        rig.drain();
        rig.wait(config.first_backoff);
    }
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(matches!(
        changes_since(&rig, 0).last(),
        Some(Command::Enable {
            connector: ConnectorId(2),
            ..
        })
    ));
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(2560, 1440, 60)));
    rig
}

#[test]
fn a_screen_that_asked_before_the_other_went_dark_asks_again_once_it_is_dark() {
    let mut rig = stepped_down_beside_a_screen_that_was_served_last();
    let start = rig.sent.len();
    assert!(rig.fake.unplug(ConnectorId(2)));
    settled(&mut rig);
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [
            Command::Enable { .. },
            Command::Enable { .. },
            Command::Disable { .. },
            Command::Enable { .. },
            Command::Enable { .. }
        ]
    ));
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
}

#[test]
fn a_screen_that_asked_before_the_other_changed_its_mode_asks_again_after_it() {
    let mut rig = stepped_down_beside_a_screen_that_was_served_last();
    let start = rig.sent.len();
    assert!(rig.fake.retune(MonitorId(2)));
    for _ in 0..60 {
        rig.drain();
        rig.wait(Config::default().first_backoff);
    }
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(
        asked_for(&rig, start).get(..5),
        Some(
            [
                at(3840, 2160, 60),
                at(3840, 2160, 30),
                at(1280, 720, 60),
                at(3840, 2160, 60),
                at(3840, 2160, 30)
            ]
            .as_slice()
        )
    );
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
    settled(&mut rig);
    assert_eq!(shown(&rig, ConnectorId(1)), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, ConnectorId(2)), Some(at(1280, 720, 60)));
}

fn lit_crtc(rig: &Rig, connector: ConnectorId) -> Option<CrtcId> {
    rig.model
        .published()
        .iter()
        .find(|screen| screen.connector == connector)
        .map(|screen| screen.crtc)
}

#[test]
fn a_stalled_screen_is_switched_off_and_lit_again_and_the_other_is_left_alone() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let before = rig.model.published();
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    let start = rig.sent.len();

    rig.inject(Event::Stalled { crtc });
    settled(&mut rig);
    assert_eq!(rig.tally.stalls, 1);
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [
            Command::Disable { connector: ConnectorId(1), crtc: off, .. },
            Command::Enable { connector: ConnectorId(1), .. },
        ] if *off == crtc
    ));
    let after = rig.model.published();
    assert_eq!(after.len(), 2);
    assert_eq!(
        after
            .iter()
            .find(|screen| screen.connector == ConnectorId(2)),
        before
            .iter()
            .find(|screen| screen.connector == ConnectorId(2))
    );
}

#[test]
fn a_stall_of_a_crtc_no_lit_screen_holds_changes_nothing() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    let free = if crtc == CrtcId(0) {
        CrtcId(1)
    } else {
        CrtcId(0)
    };
    let before = rig.model.clone();

    rig.inject(Event::Stalled { crtc: free });
    assert_eq!(rig.model, before);
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn a_stall_while_switched_away_changes_nothing() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    rig.inject(Event::Paused);
    let before = rig.model.clone();

    rig.inject(Event::Stalled { crtc });
    assert_eq!(rig.model, before);
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

fn stalls_again_and_again(rig: &mut Rig, times: usize) -> Vec<Time> {
    let mut lit = Vec::new();
    for _ in 0..times {
        let Some(crtc) = lit_crtc(rig, ConnectorId(1)) else {
            break;
        };
        rig.inject(Event::Stalled { crtc });
        let stalled_at = rig.now;
        let mut turns = 0;
        while lit_crtc(rig, ConnectorId(1)).is_none() {
            turns += 1;
            assert!(
                turns <= 64,
                "the stalled screen never came back: {:?}",
                rig.model.outputs()
            );
            let Some(wake) = rig.model.wake_at(rig.now) else {
                break;
            };
            rig.now = wake.max(rig.now.after(1));
            rig.turn(0);
            rig.drain();
        }
        assert!(lit_crtc(rig, ConnectorId(1)).is_some());
        lit.push(Time(rig.now.0 - stalled_at.0));
    }
    lit
}

#[test]
fn a_screen_that_keeps_stalling_is_lit_again_less_and_less_often() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);

    let waits = stalls_again_and_again(&mut rig, 7);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(waits.len(), 7);
    for pair in waits.windows(2) {
        assert!(pair[0] <= pair[1], "{waits:?}");
    }
    assert!(waits[0].0 >= config.first_backoff, "{waits:?}");
    assert!(waits[6].0 >= config.rescan_every, "{waits:?}");
}

#[test]
fn a_stall_long_after_the_last_one_is_counted_afresh() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let first = stalls_again_and_again(&mut rig, 5);
    assert!(first[4].0 >= 8 * config.first_backoff, "{first:?}");

    rig.wait(config.rescan_every);
    rig.drain();
    let later = stalls_again_and_again(&mut rig, 1);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(later[0].0 < 2 * config.first_backoff, "{later:?}");
}

fn only_instance(rig: &Rig) -> Option<InstanceId> {
    rig.model.outputs().keys().next().copied()
}

#[test]
fn a_switch_off_that_never_answers_keeps_the_slow_pace_of_a_screen_that_keeps_stalling() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    stalls_again_and_again(&mut rig, config.quick_retries as usize);
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    rig.inject(Event::Stalled { crtc });
    assert_eq!(
        rig.model.outputs()[&only_instance(&rig).unwrap()].stalls,
        config.quick_retries + 1
    );
    rig.fake.stall_next();
    let mut offs = Vec::new();
    let until = rig
        .now
        .after(3 * config.rescan_every + config.command_timeout);
    while rig.now < until {
        let Some(wake) = rig.model.wake_at(rig.now) else {
            break;
        };
        rig.now = wake.max(rig.now.after(1));
        let sent = rig.sent.len();
        rig.turn(0);
        rig.drain();
        if changes_since(&rig, sent)
            .iter()
            .any(|command| matches!(command, Command::Disable { .. }))
        {
            offs.push(rig.now);
        }
    }
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(offs.len() >= 2, "{offs:?}");
    assert!(
        offs[1].0 - offs[0].0 >= config.command_timeout + config.rescan_every,
        "{offs:?}"
    );
}

#[test]
fn a_switch_off_that_fails_keeps_the_slow_pace_of_a_screen_that_keeps_stalling() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    stalls_again_and_again(&mut rig, config.quick_retries as usize);
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    rig.inject(Event::Stalled { crtc });
    assert_eq!(
        rig.model.outputs()[&only_instance(&rig).unwrap()].stalls,
        config.quick_retries + 1
    );
    rig.fake.fail_next();
    let mut offs = Vec::new();
    let until = rig.now.after(3 * config.rescan_every);
    while rig.now < until {
        let Some(wake) = rig.model.wake_at(rig.now) else {
            break;
        };
        rig.now = wake.max(rig.now.after(1));
        let sent = rig.sent.len();
        rig.turn(0);
        rig.drain();
        if changes_since(&rig, sent)
            .iter()
            .any(|command| matches!(command, Command::Disable { .. }))
        {
            offs.push(rig.now);
        }
    }
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(offs.len() >= 2, "{offs:?}");
    assert!(offs[1].0 - offs[0].0 >= config.rescan_every, "{offs:?}");
}

#[test]
fn a_stall_never_brings_the_slow_retry_of_a_broken_link_forward() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.fake.keep_link_broken(ConnectorId(1));
    assert!(rig.fake.break_link(ConnectorId(1)));
    relit_at(&mut rig, 6 * config.rescan_every);
    let instance = only_instance(&rig).unwrap();
    let before = rig.model.outputs()[&instance].clone();
    assert!(before.link_failures > config.quick_retries, "{before:?}");
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();

    rig.inject(Event::Stalled { crtc });
    let after = &rig.model.outputs()[&instance];
    assert!(after.retry_at >= before.retry_at, "{before:?} {after:?}");
    assert!(
        after.retry_at >= rig.now.after(config.rescan_every),
        "{after:?} at {:?}",
        rig.now
    );
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn a_new_stall_never_brings_forward_the_retry_of_a_failure_slowed_by_earlier_stalls() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    stalls_again_and_again(&mut rig, config.quick_retries as usize + 1);
    rig.drain();
    let instance = only_instance(&rig).unwrap();
    let lit_at = rig.model.outputs()[&instance].lit_at;
    assert!(rig.model.outputs()[&instance].stalls > config.quick_retries);

    assert!(rig.fake.break_link(ConnectorId(1)));
    rig.fake.fail_next();
    let failed = rig.tally.failed;
    let mut turns = 0;
    while rig.tally.failed == failed {
        turns += 1;
        assert!(turns <= 64, "the relight never failed");
        let wake = rig.model.wake_at(rig.now).unwrap_or(rig.now.after(1));
        rig.now = wake.max(rig.now.after(1));
        rig.turn(0);
        rig.drain();
    }
    let slow = rig.model.outputs()[&instance].retry_at;
    assert!(slow >= rig.now.after(config.rescan_every), "{slow:?}");

    rig.now = lit_at.after(config.rescan_every + config.first_backoff);
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    rig.inject(Event::Stalled { crtc });
    let output = &rig.model.outputs()[&instance];
    assert!(output.retry_at >= slow, "{output:?} at {:?}", rig.now);
}

#[test]
fn old_stalls_do_not_slow_a_failure_after_the_screen_ran_well() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    stalls_again_and_again(&mut rig, config.quick_retries as usize + 1);
    settled(&mut rig);
    rig.wait(2 * config.rescan_every);
    rig.drain();
    let instance = only_instance(&rig).unwrap();
    assert!(rig.model.outputs()[&instance].stalls > config.quick_retries);

    assert!(rig.fake.break_link(ConnectorId(1)));
    rig.fake.fail_next();
    let failed = rig.tally.failed;
    let mut turns = 0;
    while rig.tally.failed == failed {
        turns += 1;
        assert!(turns <= 64, "the relight never failed");
        let wake = rig.model.wake_at(rig.now).unwrap_or(rig.now.after(1));
        rig.now = wake.max(rig.now.after(1));
        rig.turn(0);
        rig.drain();
    }
    let output = &rig.model.outputs()[&instance];
    assert!(
        output.retry_at <= rig.now.after(config.first_backoff),
        "{output:?} at {:?}",
        rig.now
    );
}

#[test]
fn old_stalls_do_not_slow_a_stall_after_a_relight_in_place() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    stalls_again_and_again(&mut rig, config.quick_retries as usize + 1);
    settled(&mut rig);
    rig.wait(2 * config.rescan_every);
    rig.drain();
    let instance = only_instance(&rig).unwrap();
    assert!(rig.model.outputs()[&instance].stalls > config.quick_retries);
    let lit_at = rig.model.outputs()[&instance].lit_at;

    assert!(rig.fake.break_link(ConnectorId(1)));
    let sent = rig.sent.len();
    let mut turns = 0;
    while enables_since(&rig, sent).is_empty() {
        turns += 1;
        assert!(turns <= 64, "the broken link was never set up again");
        let wake = rig.model.wake_at(rig.now).unwrap_or(rig.now.after(1));
        rig.now = wake.max(rig.now.after(1));
        rig.turn(0);
        rig.drain();
    }
    let output = &rig.model.outputs()[&instance];
    assert_eq!(output.lit_at, lit_at, "{output:?}");
    assert_eq!(output.stalls, 0, "{output:?}");
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    rig.inject(Event::Stalled { crtc });
    let output = &rig.model.outputs()[&instance];
    assert_eq!(output.stalls, 1, "{output:?}");
    assert!(
        output.retry_at <= rig.now.after(config.first_backoff),
        "{output:?} at {:?}",
        rig.now
    );
}

#[test]
fn a_link_repaired_in_place_does_not_restart_the_window_of_stalls() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    stalls_again_and_again(&mut rig, 1);
    rig.drain();
    let instance = only_instance(&rig).unwrap();
    let lit_at = rig.model.outputs()[&instance].lit_at;
    assert_eq!(rig.model.outputs()[&instance].stalls, 1);

    rig.now = lit_at.after(config.rescan_every * 4 / 5);
    assert!(rig.fake.break_link(ConnectorId(1)));
    let sent = rig.sent.len();
    let mut turns = 0;
    while enables_since(&rig, sent).is_empty() {
        turns += 1;
        assert!(turns <= 64, "the broken link was never set up again");
        let wake = rig.model.wake_at(rig.now).unwrap_or(rig.now.after(1));
        rig.now = wake.max(rig.now.after(1));
        rig.turn(0);
        rig.drain();
    }
    assert!(rig.now < lit_at.after(config.rescan_every));

    rig.now = lit_at.after(config.rescan_every);
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    rig.inject(Event::Stalled { crtc });
    let output = &rig.model.outputs()[&instance];
    assert_eq!(output.stalls, 1, "{output:?}");
    assert!(
        output.retry_at <= rig.now.after(config.first_backoff),
        "{output:?} at {:?}",
        rig.now
    );
}

#[test]
fn a_broken_link_seen_after_a_relight_keeps_the_slow_pace_of_stalls() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    stalls_again_and_again(&mut rig, config.quick_retries as usize + 1);
    rig.drain();
    let instance = only_instance(&rig).unwrap();
    assert!(rig.model.outputs()[&instance].stalls > config.quick_retries);

    rig.fake.keep_link_broken(ConnectorId(1));
    assert!(rig.fake.break_link(ConnectorId(1)));
    let mut turns = 0;
    while rig.model.outputs()[&instance].link_failures == 0 {
        turns += 1;
        assert!(turns <= 64, "the broken link was never seen again");
        let wake = rig.model.wake_at(rig.now).unwrap_or(rig.now.after(1));
        rig.now = wake.max(rig.now.after(1));
        rig.turn(0);
        rig.drain();
    }
    let output = &rig.model.outputs()[&instance];
    assert!(
        output.retry_at >= rig.now.after(config.rescan_every),
        "{output:?} at {:?}",
        rig.now
    );
}

#[test]
fn a_vt_switch_starts_the_stall_count_afresh() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    stalls_again_and_again(&mut rig, config.quick_retries as usize + 1);
    settled(&mut rig);
    rig.inject(Event::Paused);
    rig.inject(Event::Resumed);
    settled(&mut rig);
    let instance = only_instance(&rig).unwrap();
    assert_eq!(rig.model.outputs()[&instance].stalls, 0);

    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    rig.inject(Event::Stalled { crtc });
    assert_eq!(
        rig.model.outputs()[&instance].retry_at,
        rig.now.after(config.first_backoff)
    );
}

fn instance_on(rig: &Rig, connector: ConnectorId) -> Option<InstanceId> {
    rig.model
        .outputs()
        .iter()
        .find(|(_, output)| output.connector == connector && output.wanted())
        .map(|(instance, _)| *instance)
}

fn failing_for(rig: &mut Rig, attempts: usize, config: Config) {
    let start = rig.sent.len();
    let mut turns = 0;
    loop {
        let tried = changes_since(rig, start)
            .iter()
            .filter(|command| matches!(command, Command::Enable { .. }))
            .count();
        if tried >= attempts {
            break;
        }
        turns += 1;
        assert!(
            turns <= 64,
            "wanted {attempts} tries to light the screen, saw {tried}"
        );
        rig.fake.fail_next();
        let Some(wake) = rig.model.wake_at(rig.now) else {
            rig.wait(config.first_backoff);
            rig.drain();
            continue;
        };
        rig.now = wake.max(rig.now.after(1));
        rig.turn(0);
        rig.drain();
    }
}

#[test]
fn a_screen_is_quarantined_only_once_its_quick_retries_are_used_up() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    rig.fake.fail_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    failing_for(&mut rig, config.quick_retries as usize - 1, config);
    assert_eq!(
        rig.model.outputs()[&instance].failures,
        config.quick_retries
    );
    assert!(!rig.model.quarantined(instance));

    failing_for(&mut rig, 1, config);
    assert!(rig.model.quarantined(instance));
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn a_quarantined_screen_lights_at_its_slow_retry_and_leaves_the_quarantine() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    rig.fake.fail_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    failing_for(&mut rig, config.quick_retries as usize + 1, config);
    assert!(rig.model.quarantined(instance));

    rig.wait(config.rescan_every);
    rig.drain();
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
    assert!(!rig.model.quarantined(instance));
}

#[test]
fn a_vt_switch_ends_the_quarantine() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    rig.fake.fail_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    failing_for(&mut rig, config.quick_retries as usize + 1, config);
    assert!(rig.model.quarantined(instance));

    rig.inject(Event::Paused);
    assert!(!rig.model.quarantined(instance));
    rig.inject(Event::Resumed);
    settled(&mut rig);
    assert!(!rig.model.quarantined(instance));
    assert_eq!(rig.model.outputs()[&instance].tries(), 0);
}

#[test]
fn a_vt_switch_forgets_the_count_of_a_link_that_stays_broken() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.fake.keep_link_broken(ConnectorId(1));
    assert!(rig.fake.break_link(ConnectorId(1)));
    relit_at(&mut rig, 6 * config.rescan_every);
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    assert!(rig.model.outputs()[&instance].link_failures > config.quick_retries);
    assert!(rig.model.quarantined(instance));

    rig.inject(Event::Paused);
    rig.inject(Event::Resumed);
    let mut turns = 0;
    while rig.model.outputs()[&instance].hold != bach_model::Hold::Nothing {
        turns += 1;
        assert!(turns <= 256, "the reset never finished after the VT switch");
        if rig.fake.pending() > 0 {
            rig.turn(1);
        } else {
            let wake = rig.model.wake_at(rig.now).unwrap_or(rig.now.after(1));
            rig.now = wake.max(rig.now.after(1));
            rig.turn(0);
        }
    }
    let output = &rig.model.outputs()[&instance];
    assert_eq!(output.link_failures, 0, "{output:?}");
    assert!(!rig.model.quarantined(instance));
}

#[test]
fn a_replugged_monitor_starts_outside_the_quarantine() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    rig.fake.fail_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    failing_for(&mut rig, config.quick_retries as usize + 1, config);
    assert!(rig.model.quarantined(instance));

    assert!(rig.fake.unplug(ConnectorId(1)));
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let again = instance_on(&rig, ConnectorId(1)).unwrap();
    assert_ne!(again, instance);
    assert!(!rig.model.quarantined(again));
}

#[test]
fn a_screen_that_keeps_stalling_is_quarantined_while_it_is_not_shown() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    stalls_again_and_again(&mut rig, config.quick_retries as usize + 1);
    assert!(!rig.model.quarantined(instance));
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    rig.inject(Event::Stalled { crtc });
    assert!(rig.model.quarantined(instance));
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn a_retry_asked_for_lights_a_screen_that_is_put_aside_at_once() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    rig.fake.fail_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    failing_for(&mut rig, config.quick_retries as usize + 1, config);
    rig.drain();
    assert!(rig.model.quarantined(instance));
    rig.turn(0);
    let asked = rig.now;
    let start = rig.sent.len();
    assert!(changes_since(&rig, start).is_empty());

    rig.inject(Event::Retry);
    assert!(!rig.model.quarantined(instance));
    assert_eq!(rig.tally.retried, 1);
    rig.turn(0);
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [Command::Enable { instance: lit, .. }] if *lit == instance
    ));
    assert_eq!(rig.now, asked);
    rig.drain();
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
    assert_eq!(rig.model.outputs()[&instance].tries(), 0);
}

#[test]
fn a_retry_asked_for_gives_the_screen_its_quick_retries_again() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    rig.fake.fail_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    failing_for(&mut rig, config.quick_retries as usize + 1, config);
    rig.drain();
    assert!(rig.model.quarantined(instance));

    rig.inject(Event::Retry);
    let asked = rig.now;
    failing_for(&mut rig, config.quick_retries as usize, config);
    rig.drain();
    assert!(!rig.model.quarantined(instance));
    assert_eq!(
        rig.model.outputs()[&instance].failures,
        config.quick_retries
    );
    assert!(rig.now < asked.after(config.rescan_every));
    failing_for(&mut rig, 1, config);
    rig.drain();
    assert!(rig.model.quarantined(instance));
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn a_retry_asked_for_does_nothing_for_a_screen_that_is_not_put_aside() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), config);
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    rig.fake.fail_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    failing_for(&mut rig, 2, config);
    rig.drain();
    assert!(!rig.model.quarantined(instance));
    let before = rig.model.clone();
    let start = rig.sent.len();

    rig.inject(Event::Retry);
    assert!(rig.model == before);
    assert_eq!(rig.tally.retried, 0);
    rig.turn(0);
    assert!(changes_since(&rig, start).is_empty());
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn a_retry_asked_for_while_the_session_is_away_does_nothing() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    settled(&mut rig);
    rig.fake.fail_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    failing_for(&mut rig, config.quick_retries as usize + 1, config);
    rig.drain();
    assert!(rig.model.quarantined(instance));
    rig.inject(Event::Paused);
    let before = rig.model.clone();

    rig.inject(Event::Retry);
    assert!(rig.model == before);
    rig.turn(0);
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn a_retry_asked_for_forgets_the_count_of_a_link_that_kept_breaking() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.fake.keep_link_broken(ConnectorId(1));
    assert!(rig.fake.break_link(ConnectorId(1)));
    relit_at(&mut rig, 6 * config.rescan_every);
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    let before = rig.model.outputs()[&instance].clone();
    assert!(before.link_failures > config.quick_retries, "{before:?}");
    assert_eq!((before.failures, before.stalls), (0, 0), "{before:?}");
    assert!(rig.model.quarantined(instance));

    rig.inject(Event::Retry);
    let output = &rig.model.outputs()[&instance];
    assert_eq!(output.link_failures, 0, "{output:?}");
    assert!(!rig.model.quarantined(instance));
}

#[test]
fn a_retry_asked_for_forgets_the_stalls_of_a_screen_that_is_put_aside() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let instance = instance_on(&rig, ConnectorId(1)).unwrap();
    stalls_again_and_again(&mut rig, config.quick_retries as usize + 1);
    let crtc = lit_crtc(&rig, ConnectorId(1)).unwrap();
    rig.inject(Event::Stalled { crtc });
    assert!(rig.model.quarantined(instance));

    rig.inject(Event::Retry);
    assert!(!rig.model.quarantined(instance));
    assert_eq!(rig.model.outputs()[&instance].stalls, 0);
    let asked = rig.now;
    rig.turn(0);
    rig.drain();
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
    assert!(rig.now < asked.after(config.rescan_every));
}

fn resets_since(rig: &Rig, start: usize) -> usize {
    changes_since(rig, start)
        .iter()
        .filter(|c| matches!(c, Command::Reset { .. }))
        .count()
}

#[test]
fn a_model_told_it_is_broken_forgets_every_output_and_resets_the_display_before_it_lights_any() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let old: Vec<InstanceId> = rig.model.outputs().keys().copied().collect();
    assert_eq!(old.len(), 2);
    let start = rig.sent.len();
    let broke = rig.now;

    rig.inject(Event::Broken);
    assert!(rig.model.outputs().is_empty());
    assert!(rig.model.published().is_empty());
    assert!(rig.model.needs_reset());
    assert_eq!(rig.fake.driving().len(), 2);
    rig.turn(0);
    assert!(matches!(
        changes_since(&rig, start).as_slice(),
        [Command::Reset { .. }]
    ));
    assert_eq!(rig.now, broke);
    rig.drain();

    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 2);
    assert_eq!(rig.fake.driving().len(), 2);
    assert!(rig.model.outputs().keys().all(|id| !old.contains(id)));
    assert_eq!(rig.tally.breaks, 1);
    settled(&mut rig);
}

#[test]
fn an_answer_to_a_change_from_before_the_model_broke_changes_nothing() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    settled(&mut rig);
    rig.fake.stall_next();
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    rig.drain();
    assert_eq!(rig.fake.stalled(), 1);
    assert!(rig.model.in_flight().is_some());

    rig.inject(Event::Broken);
    assert!(rig.model.in_flight().is_none());
    rig.fake.release_stalled();
    let stale = rig.tally.stale;
    rig.drain();
    assert!(rig.tally.stale > stale);
    assert_eq!(rig.problems(), NO_PROBLEMS);

    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 1);
    assert_eq!(rig.fake.driving().len(), 1);
}

#[test]
fn a_model_that_breaks_again_right_after_it_started_over_waits_longer_each_time() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.inject(Event::Broken);
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.model.published().len(), 1);

    for wait in [config.first_backoff, 2 * config.first_backoff] {
        let start = rig.sent.len();
        rig.inject(Event::Broken);
        rig.turn(0);
        assert_eq!(resets_since(&rig, start), 0);
        rig.wait(wait - 1);
        assert_eq!(resets_since(&rig, start), 0);
        assert!(rig.model.published().is_empty());
        rig.wait(1);
        assert_eq!(resets_since(&rig, start), 1);
        rig.drain();
        assert_eq!(rig.model.published().len(), 1);
    }
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
}

#[test]
fn a_model_that_keeps_breaking_is_started_over_once_in_a_rescan_interval_at_most() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    for _ in 0..=config.quick_retries + 1 {
        rig.inject(Event::Broken);
        while rig.model.published().is_empty() {
            let wake = rig.model.wake_at(rig.now).unwrap();
            rig.wait(wake.0.saturating_sub(rig.now.0).max(1));
            rig.drain();
        }
    }
    let start = rig.sent.len();
    let broke = rig.now;
    rig.inject(Event::Broken);
    rig.wait(config.rescan_every - 1);
    assert_eq!(resets_since(&rig, start), 0);
    rig.wait(1);
    assert_eq!(resets_since(&rig, start), 1);
    assert_eq!(rig.now, broke.after(config.rescan_every));
    assert_eq!(rig.problems(), NO_PROBLEMS);
    rig.drain();
    settled(&mut rig);
}

#[test]
fn a_model_that_broke_long_ago_is_started_over_at_once_when_it_breaks_again() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.inject(Event::Broken);
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.model.published().len(), 1);
    rig.inject(Event::Broken);
    rig.wait(config.first_backoff);
    rig.drain();
    assert_eq!(rig.model.published().len(), 1);
    rig.wait(config.rescan_every);
    rig.drain();

    let start = rig.sent.len();
    rig.inject(Event::Broken);
    rig.turn(0);
    assert_eq!(resets_since(&rig, start), 1);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    rig.drain();
    settled(&mut rig);
}

#[test]
fn a_break_while_the_reset_is_still_owed_does_not_put_the_reset_off() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let start = rig.sent.len();

    rig.inject(Event::Broken);
    rig.inject(Event::Broken);
    rig.inject(Event::Broken);
    rig.turn(0);
    assert_eq!(resets_since(&rig, start), 1);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_model_that_broke_again_asks_nothing_of_the_card_until_its_wait_is_over() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.inject(Event::Broken);
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.model.published().len(), 1);
    let start = rig.sent.len();

    rig.inject(Event::Broken);
    rig.turn(0);
    assert_eq!(rig.sent.len(), start);
    rig.wait(config.first_backoff - 1);
    assert_eq!(rig.sent.len(), start);
    rig.wait(1);
    let asked = rig.sent.get(start..).unwrap_or_default();
    assert!(
        matches!(asked, [Command::Scan { .. }, Command::Reset { .. }]),
        "{asked:?}"
    );
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_break_while_the_model_waits_to_start_over_neither_hastens_the_new_start_nor_puts_it_off() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.inject(Event::Broken);
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.model.published().len(), 1);
    let start = rig.sent.len();
    let broke = rig.now;

    rig.inject(Event::Broken);
    rig.turn(0);
    rig.wait(10);
    rig.inject(Event::Broken);
    rig.turn(0);
    assert_eq!(rig.sent.len(), start);
    rig.wait(config.first_backoff - 11);
    assert_eq!(rig.sent.len(), start);
    rig.wait(1);
    assert_eq!(resets_since(&rig, start), 1);
    assert_eq!(rig.now, broke.after(config.first_backoff));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 1);
    settled(&mut rig);
}

#[test]
fn a_model_told_it_is_broken_while_switched_away_waits_for_the_way_back() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.fake.pause();
    rig.drain();
    let start = rig.sent.len();

    rig.inject(Event::Broken);
    rig.inject(Event::Broken);
    rig.drain();
    assert_eq!(rig.sent.len(), start);
    assert_eq!(rig.model.wake_at(rig.now), None);
    assert!(rig.model.outputs().is_empty());

    rig.fake.resume();
    rig.turn(1);
    assert_eq!(resets_since(&rig, start), 1);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.fake.driving().len(), 1);
    settled(&mut rig);
}

fn lightings_since(rig: &Rig, start: usize) -> usize {
    changes_since(rig, start)
        .iter()
        .filter(|command| matches!(command, Command::Enable { .. }))
        .count()
}

fn passes(rig: &mut Rig, millis: u64) {
    let until = rig.now.after(millis);
    while rig.now < until {
        rig.wait(250);
        rig.drain();
    }
}

#[test]
fn screens_asked_off_are_all_switched_off_and_nothing_is_lit_until_they_are_asked_on() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    let start = rig.sent.len();

    rig.inject(Event::Standby);
    assert!(rig.model.published().is_empty());
    rig.turn(0);
    rig.drain();
    assert!(rig.fake.driving().is_empty());
    assert_eq!(resets_since(&rig, start), 1);
    passes(&mut rig, 4 * config.rescan_every);
    assert!(rig.fake.driving().is_empty());
    assert_eq!(changes_since(&rig, start).len(), 1);
    assert!(scans_since(&rig, start) >= 4);
    assert_eq!(rig.model.outputs().len(), 2);
    assert_eq!(rig.tally.standbys, 1);
    assert_eq!(rig.problems(), NO_PROBLEMS);

    let asked = rig.now;
    rig.inject(Event::Roused);
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.fake.driving().len(), 2);
    assert_eq!(rig.now, asked);
    assert_eq!(resets_since(&rig, start), 1);
    assert_eq!(lightings_since(&rig, start), 2);
    settled(&mut rig);
}

#[test]
fn asking_again_for_screens_off_or_for_screens_on_changes_nothing() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let start = rig.sent.len();

    rig.inject(Event::Roused);
    rig.turn(0);
    assert_eq!(rig.sent.len(), start);
    assert_eq!(rig.fake.driving().len(), 1);

    rig.inject(Event::Standby);
    rig.turn(0);
    rig.drain();
    let dark = rig.model.clone();
    rig.inject(Event::Standby);
    assert!(rig.model == dark);
    rig.turn(0);
    rig.drain();
    assert_eq!(resets_since(&rig, start), 1);
    assert_eq!(rig.tally.standbys, 1);

    rig.inject(Event::Roused);
    rig.inject(Event::Roused);
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(resets_since(&rig, start), 1);
    assert_eq!(lightings_since(&rig, start), 1);
    settled(&mut rig);
}

#[test]
fn a_monitor_plugged_in_while_the_screens_are_asked_off_is_seen_and_lit_only_when_they_are_asked_on()
 {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.inject(Event::Standby);
    rig.turn(0);
    rig.drain();
    let start = rig.sent.len();

    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    rig.drain();
    passes(&mut rig, 2 * config.rescan_every);
    assert_eq!(rig.model.outputs().len(), 2);
    assert!(changes_since(&rig, start).is_empty());
    assert!(rig.fake.driving().is_empty());
    assert_eq!(rig.problems(), NO_PROBLEMS);

    rig.inject(Event::Roused);
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.published().len(), 2);
    assert_eq!(resets_since(&rig, start), 0);
    settled(&mut rig);
}

#[test]
fn a_monitor_unplugged_while_the_screens_are_asked_off_is_forgotten_and_not_lit_later() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    rig.inject(Event::Standby);
    rig.turn(0);
    rig.drain();
    let start = rig.sent.len();

    assert!(rig.fake.unplug(ConnectorId(1)));
    rig.drain();
    passes(&mut rig, config.rescan_every);
    assert_eq!(rig.model.outputs().len(), 1);
    assert!(changes_since(&rig, start).is_empty());

    rig.inject(Event::Roused);
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let published = rig.model.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].connector, ConnectorId(2));
    settled(&mut rig);
}

#[test]
fn screens_asked_off_stay_dark_through_a_vt_switch_a_sleep_and_a_new_card() {
    let mut rig = Rig::new(sample::fake(2, &[0b11, 0b11]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    assert!(rig.fake.plug(ConnectorId(2), MonitorId(2)));
    settled(&mut rig);
    rig.inject(Event::Standby);
    rig.turn(0);
    rig.drain();
    let start = rig.sent.len();

    rig.fake.pause();
    rig.drain();
    rig.fake.resume();
    rig.drain();
    assert_eq!(resets_since(&rig, start), 1);
    rig.nap(true, |_| {});
    rig.drain();
    assert_eq!(resets_since(&rig, start), 2);
    rig.nap(false, |_| {});
    rig.drain();
    assert_eq!(resets_since(&rig, start), 3);
    rig.fake.replace_card();
    rig.drain();
    assert_eq!(resets_since(&rig, start), 4);
    rig.inject(Event::Broken);
    rig.turn(0);
    rig.drain();
    assert_eq!(resets_since(&rig, start), 5);
    assert_eq!(lightings_since(&rig, start), 0);
    assert!(rig.fake.driving().is_empty());
    assert!(rig.model.standby());
    assert_eq!(rig.problems(), NO_PROBLEMS);

    rig.inject(Event::Roused);
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.fake.driving().len(), 2);
    settled(&mut rig);
}

#[test]
fn screens_asked_off_while_switched_away_are_switched_off_on_the_way_back() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    rig.fake.pause();
    rig.drain();
    let start = rig.sent.len();

    rig.inject(Event::Standby);
    rig.turn(0);
    assert_eq!(rig.sent.len(), start);
    assert_eq!(rig.model.wake_at(rig.now), None);
    rig.fake.resume();
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(resets_since(&rig, start), 1);
    assert_eq!(lightings_since(&rig, start), 0);
    assert!(rig.fake.driving().is_empty());

    rig.inject(Event::Roused);
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.fake.driving().len(), 1);
    settled(&mut rig);
}

#[test]
fn an_answer_to_a_lighting_from_before_the_screens_were_asked_off_changes_nothing() {
    let mut rig = Rig::new(sample::fake(1, &[0b1]), Config::default());
    settled(&mut rig);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    let mut budget = 16;
    while rig.model.in_flight().is_none() && budget > 0 {
        rig.turn(1);
        budget -= 1;
    }
    assert!(rig.model.in_flight().is_some());
    assert_eq!(rig.fake.driving().len(), 1);
    let start = rig.sent.len();

    rig.inject(Event::Standby);
    assert!(rig.model.in_flight().is_none());
    rig.turn(0);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert!(rig.tally.stale >= 1);
    assert_eq!(resets_since(&rig, start), 1);
    assert!(rig.fake.driving().is_empty());
    assert!(rig.model.published().is_empty());
}

#[test]
fn asking_the_screens_on_and_off_again_does_not_hurry_a_switch_off_that_failed() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let start = rig.sent.len();
    let moment = config.first_backoff / 10;
    let on_and_off = |rig: &mut Rig| {
        rig.wait(moment);
        rig.inject(Event::Roused);
        rig.turn(0);
        rig.drain();
        rig.wait(moment);
        rig.inject(Event::Standby);
        rig.turn(0);
        rig.drain();
    };

    rig.fake.fail_next();
    rig.inject(Event::Standby);
    rig.turn(0);
    rig.drain();
    let first = rig.now.after(config.first_backoff);
    on_and_off(&mut rig);
    on_and_off(&mut rig);
    assert_eq!(resets_since(&rig, start), 1);
    assert_eq!(rig.model.wake_at(rig.now), Some(first));

    rig.fake.fail_next();
    rig.wait(config.first_backoff - 4 * moment);
    rig.drain();
    assert_eq!(resets_since(&rig, start), 2);
    let second = rig.now.after(2 * config.first_backoff);
    on_and_off(&mut rig);
    on_and_off(&mut rig);
    assert_eq!(resets_since(&rig, start), 2);
    assert_eq!(rig.model.wake_at(rig.now), Some(second));

    rig.wait(2 * config.first_backoff - 4 * moment - 1);
    rig.drain();
    assert_eq!(resets_since(&rig, start), 2);
    rig.wait(1);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(resets_since(&rig, start), 3);
    assert!(rig.model.standby() && !rig.model.needs_reset());
    assert_eq!(lightings_since(&rig, start), 0);
    assert!(rig.fake.driving().is_empty());
}

#[test]
fn screens_asked_on_before_the_switch_off_worked_are_lit_only_after_the_display_is_reset() {
    let config = Config::default();
    let mut rig = Rig::new(sample::fake(1, &[0b1]), config);
    assert!(rig.fake.plug(ConnectorId(1), MonitorId(1)));
    settled(&mut rig);
    let start = rig.sent.len();

    rig.fake.fail_next();
    rig.inject(Event::Standby);
    rig.turn(0);
    rig.drain();
    assert!(rig.model.needs_reset());
    rig.inject(Event::Roused);
    rig.turn(0);
    rig.drain();
    assert_eq!(lightings_since(&rig, start), 0);
    passes(&mut rig, config.rescan_every);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(resets_since(&rig, start), 2);
    assert_eq!(lightings_since(&rig, start), 1);
    settled(&mut rig);
}

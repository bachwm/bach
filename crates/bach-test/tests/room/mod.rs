use bach_model::{Command, Config, ConnectorId, CrtcId, Event, Mode, MonitorId};
use bach_test::{Fake, Rig};

const NO_PROBLEMS: &[String] = &[];
const FIRST: ConnectorId = ConnectorId(1);
const SECOND: ConnectorId = ConnectorId(2);
const THIRD: ConnectorId = ConnectorId(3);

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

fn desk(room: u64, monitors: Vec<Vec<Mode>>) -> Rig {
    let crtcs: Vec<CrtcId> = (0..3).map(CrtcId).collect();
    let mut ports: Vec<(ConnectorId, Vec<CrtcId>)> =
        (1..=3).map(|n| (ConnectorId(n), crtcs.clone())).collect();
    ports.push((ConnectorId(4), Vec::new()));
    let monitors = (1..).map(MonitorId).zip(monitors).collect();
    let mut fake = Fake::new(crtcs, ports, monitors);
    fake.give_room(Some(room));
    let mut rig = Rig::new(fake, Config::default());
    settled(&mut rig);
    rig
}

fn plugged(rig: &mut Rig, connector: ConnectorId) {
    assert!(rig.fake.plug(connector, MonitorId(connector.0)));
    settled(rig);
}

fn settled(rig: &mut Rig) {
    let result = rig.settle();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(result, Ok(()));
}

fn shown(rig: &Rig, connector: ConnectorId) -> Option<Mode> {
    rig.model
        .published()
        .iter()
        .find(|p| p.connector == connector)
        .map(|p| p.mode)
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Light(ConnectorId, Mode),
    Ask(ConnectorId, Mode, ConnectorId, Mode),
    Other,
}

fn steps_since(rig: &Rig, start: usize) -> Vec<Step> {
    rig.sent
        .get(start..)
        .unwrap_or_default()
        .iter()
        .filter(|command| !matches!(command, Command::Scan { .. }))
        .map(|command| match *command {
            Command::Enable {
                connector, mode, ..
            } => Step::Light(connector, mode),
            Command::Test { new, lowered, .. } => {
                Step::Ask(new.connector, new.mode, lowered.connector, lowered.mode)
            }
            _ => Step::Other,
        })
        .collect()
}

fn asked_since(rig: &Rig, start: usize) -> Vec<Step> {
    let mut steps = steps_since(rig, start);
    steps.retain(|step| matches!(step, Step::Ask(..)));
    steps
}

fn later(rig: &mut Rig, rounds: u32) {
    let every = Config::default().rescan_every;
    for _ in 0..rounds {
        rig.wait(every);
        rig.drain();
    }
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

fn turns_until(rig: &mut Rig, there: impl Fn(&Rig) -> bool) {
    for _ in 0..200 {
        if there(rig) {
            return;
        }
        rig.turn(1);
    }
    assert!(
        there(rig),
        "what the scenario waits for did not come in 200 turns"
    );
}

fn tight() -> (Rig, usize) {
    let room = load(at(2560, 1440, 60)) + load(at(1280, 720, 60));
    let mut rig = desk(room, vec![big(), small()]);
    plugged(&mut rig, FIRST);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    let start = rig.sent.len();
    (rig, start)
}

#[test]
fn a_lit_screen_steps_down_so_that_a_new_one_fits() {
    let (mut rig, start) = tight();
    plugged(&mut rig, SECOND);
    assert_eq!(
        steps_since(&rig, start),
        [
            Step::Light(SECOND, at(1920, 1080, 60)),
            Step::Light(FIRST, at(3840, 2160, 60)),
            Step::Light(SECOND, at(1280, 720, 60)),
            Step::Ask(SECOND, at(1280, 720, 60), FIRST, at(2560, 1440, 60)),
            Step::Light(FIRST, at(2560, 1440, 60)),
            Step::Light(SECOND, at(1920, 1080, 60)),
            Step::Light(SECOND, at(1280, 720, 60)),
            Step::Light(FIRST, at(3840, 2160, 60)),
            Step::Light(FIRST, at(3840, 2160, 30)),
        ]
    );
    assert_eq!(shown(&rig, FIRST), Some(at(2560, 1440, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
    assert_eq!((rig.tally.tested, rig.tally.fitted), (1, 1));
}

#[test]
fn the_new_screen_is_lit_without_waiting_once_room_is_made() {
    let (mut rig, _) = tight();
    let before = rig.now;
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    rig.drain();
    assert_eq!(rig.now, before);
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn a_test_changes_nothing_on_the_display() {
    let (mut rig, start) = tight();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| !asked_since(rig, start).is_empty());
    assert_eq!(
        rig.fake.driving().values().collect::<Vec<_>>(),
        [&(FIRST, at(3840, 2160, 30))]
    );
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(rig.problems(), NO_PROBLEMS);
}

#[test]
fn the_screen_that_was_connected_last_gives_way_first() {
    let room = 2 * load(at(3840, 2160, 30)) + load(at(1280, 720, 60)) - 1;
    let mut rig = desk(room, vec![big(), big(), small()]);
    plugged(&mut rig, FIRST);
    plugged(&mut rig, SECOND);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), Some(at(3840, 2160, 30)));

    let start = rig.sent.len();
    plugged(&mut rig, THIRD);
    assert_eq!(
        asked_since(&rig, start),
        [Step::Ask(
            THIRD,
            at(1280, 720, 60),
            SECOND,
            at(2560, 1440, 60)
        )]
    );
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), Some(at(2560, 1440, 60)));
    assert_eq!(shown(&rig, THIRD), Some(at(1280, 720, 60)));
}

#[test]
fn every_lit_screen_is_asked_one_rung_at_a_time_and_none_twice() {
    let room = 2 * load(at(1920, 1080, 60));
    let mut rig = desk(room, vec![small(), small(), vec![at(3840, 2160, 60)]]);
    plugged(&mut rig, FIRST);
    plugged(&mut rig, SECOND);
    let start = rig.sent.len();
    assert!(rig.fake.plug(THIRD, MonitorId(3)));
    later(&mut rig, 10);
    assert_eq!(
        asked_since(&rig, start),
        [
            Step::Ask(THIRD, at(3840, 2160, 60), SECOND, at(1280, 720, 60)),
            Step::Ask(THIRD, at(3840, 2160, 60), FIRST, at(1280, 720, 60)),
        ]
    );
    assert_eq!(shown(&rig, FIRST), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, THIRD), None);
    assert_eq!(rig.settle(), Ok(()));
}

#[test]
fn two_screens_are_never_lowered_together() {
    let both_low = 2 * load(at(1280, 720, 60)) + load(at(1920, 1200, 60));
    let mut rig = desk(both_low, vec![small(), small(), vec![at(1920, 1200, 60)]]);
    plugged(&mut rig, FIRST);
    plugged(&mut rig, SECOND);
    assert_eq!(shown(&rig, FIRST), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
    let start = rig.sent.len();
    plugged(&mut rig, THIRD);
    assert_eq!(asked_since(&rig, start).len(), 2);
    assert_eq!(shown(&rig, FIRST), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, THIRD), None);
}

#[test]
fn a_monitor_no_screen_could_make_room_for_is_asked_about_again_when_something_changes() {
    let mut rig = desk(load(at(1920, 1080, 60)), vec![small(), big(), small()]);
    plugged(&mut rig, FIRST);
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    later(&mut rig, 3);
    assert_eq!(asked_since(&rig, start).len(), 1);
    assert_eq!(shown(&rig, SECOND), None);

    rig.fake
        .give_room(Some(load(at(1920, 1080, 60)) + load(at(1280, 720, 60))));
    later(&mut rig, 3);
    assert_eq!(asked_since(&rig, start).len(), 1);
    assert_eq!(shown(&rig, SECOND), None);

    assert!(rig.fake.plug(ConnectorId(4), MonitorId(3)));
    settled(&mut rig);
    assert_eq!(asked_since(&rig, start).len(), 2);
    assert_eq!(shown(&rig, FIRST), Some(at(1280, 720, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
}

#[test]
fn a_screen_that_gave_way_gets_back_what_fits_beside_the_new_one() {
    let odd = vec![at(1920, 1080, 30), at(1280, 720, 144)];
    let mut rig = desk(300_000_000_000, vec![big(), odd]);
    plugged(&mut rig, FIRST);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    let start = rig.sent.len();
    plugged(&mut rig, SECOND);
    assert_eq!(
        asked_since(&rig, start),
        [
            Step::Ask(SECOND, at(1280, 720, 144), FIRST, at(2560, 1440, 60)),
            Step::Ask(SECOND, at(1280, 720, 144), FIRST, at(1920, 1080, 60)),
        ]
    );
    assert_eq!(shown(&rig, FIRST), Some(at(2560, 1440, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 30)));
}

#[test]
fn a_test_the_display_cannot_answer_leaves_every_screen_as_it_is() {
    let config = Config::default();
    let (mut rig, start) = tight();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| {
        steps_since(rig, start).last() == Some(&Step::Light(SECOND, at(1280, 720, 60)))
    });
    rig.fake.fail_next();
    rig.drain();
    assert_eq!(asked_since(&rig, start).len(), 1);
    assert_eq!(steps_since(&rig, start).len(), 4);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), None);

    rig.wait(config.rescan_every - 1);
    rig.drain();
    assert_eq!(steps_since(&rig, start).len(), 4);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    settled(&mut rig);
    assert_eq!(asked_since(&rig, start).len(), 2);
    assert_eq!(shown(&rig, FIRST), Some(at(2560, 1440, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
}

#[test]
fn a_test_whose_answer_never_comes_leaves_every_screen_as_it_is() {
    let config = Config::default();
    let (mut rig, start) = tight();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| {
        steps_since(rig, start).last() == Some(&Step::Light(SECOND, at(1280, 720, 60)))
    });
    rig.fake.drop_next();
    rig.drain();
    assert_eq!(asked_since(&rig, start).len(), 1);
    rig.wait(config.command_timeout);
    rig.drain();
    assert_eq!(steps_since(&rig, start).len(), 4);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(rig.problems(), NO_PROBLEMS);

    rig.wait(config.rescan_every - 1);
    rig.drain();
    assert_eq!(steps_since(&rig, start).len(), 4);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    rig.wait(1);
    rig.drain();
    assert_eq!(
        steps_since(&rig, start).get(4),
        Some(&Step::Light(SECOND, at(1920, 1080, 60)))
    );

    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(2560, 1440, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
}

#[test]
fn a_new_screen_that_cannot_be_lit_after_all_gives_the_room_back_and_gets_none_again() {
    let (mut rig, start) = tight();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| {
        shown(rig, FIRST) == Some(at(2560, 1440, 60))
    });
    rig.fake.refuse_lighting(SECOND);
    assert_eq!(rig.settle_around_broken_screens(60_000), Ok(()));
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), None);
    assert_eq!(asked_since(&rig, start).len(), 1);
    let changes = steps_since(&rig, start)
        .into_iter()
        .filter(|step| {
            *step == Step::Light(FIRST, at(2560, 1440, 60))
                || *step == Step::Light(FIRST, at(3840, 2160, 30))
        })
        .count();
    assert_eq!(changes, 2);
}

#[test]
fn a_screen_that_is_setting_up_again_is_not_asked_to_give_way() {
    let (mut rig, start) = tight();
    rig.fake.keep_link_broken(FIRST);
    assert!(rig.fake.break_link(FIRST));
    rig.drain();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    later(&mut rig, 3);
    assert!(asked_since(&rig, start).is_empty());
    assert_eq!(shown(&rig, SECOND), None);

    rig.fake.clear_faults();
    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(2560, 1440, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
}

#[test]
fn a_vt_switch_in_the_middle_of_the_search_starts_everything_from_the_top() {
    let (mut rig, start) = tight();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| !asked_since(rig, start).is_empty());
    rig.fake.pause();
    rig.drain();
    assert!(rig.model.published().is_empty());
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 2);
}

#[test]
fn the_search_waits_until_a_lit_screen_has_tried_its_better_modes() {
    let mut rig = desk(
        load(at(2560, 1440, 60)) + 20_000_000_000,
        vec![big(), small()],
    );
    plugged(&mut rig, FIRST);
    assert_eq!(shown(&rig, FIRST), Some(at(2560, 1440, 60)));
    let (start, before) = (rig.sent.len(), rig.now);
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    rig.drain();
    assert_eq!(rig.now, before);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(
        steps_since(&rig, start).get(..6),
        Some(
            [
                Step::Light(SECOND, at(1920, 1080, 60)),
                Step::Light(FIRST, at(3840, 2160, 60)),
                Step::Light(SECOND, at(1280, 720, 60)),
                Step::Light(FIRST, at(3840, 2160, 30)),
                Step::Ask(SECOND, at(1280, 720, 60), FIRST, at(1920, 1080, 60)),
                Step::Light(FIRST, at(1920, 1080, 60)),
            ]
            .as_slice()
        )
    );
    assert_eq!(shown(&rig, FIRST), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
    settled(&mut rig);
}

#[test]
fn room_is_made_for_one_monitor_after_the_other() {
    let room = load(at(2560, 1440, 60)) + load(at(1280, 720, 60));
    let mut rig = desk(room, vec![big(), small(), small()]);
    plugged(&mut rig, FIRST);
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    assert!(rig.fake.plug(THIRD, MonitorId(3)));
    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
    assert_eq!(shown(&rig, THIRD), Some(at(1280, 720, 60)));
    assert_eq!(rig.tally.fitted, 2);
}

#[test]
fn two_dark_monitors_that_share_the_last_free_part_of_the_card_both_get_their_search() {
    let crtcs = vec![CrtcId(0), CrtcId(1)];
    let ports = (1..=3).map(|n| (ConnectorId(n), crtcs.clone())).collect();
    let single = vec![at(1920, 1080, 60)];
    let monitors = vec![
        (MonitorId(1), single.clone()),
        (MonitorId(2), single.clone()),
        (MonitorId(3), single),
    ];
    let mut fake = Fake::new(crtcs, ports, monitors);
    fake.give_room(Some(load(at(1920, 1080, 60))));
    let mut rig = Rig::new(fake, Config::default());
    plugged(&mut rig, FIRST);
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    assert!(rig.fake.plug(THIRD, MonitorId(3)));
    later(&mut rig, 10);
    assert!(asked_since(&rig, start).is_empty());
    assert_eq!(rig.settle(), Ok(()));
    let sought: Vec<bool> = rig.model.outputs().values().map(|o| o.sought).collect();
    assert_eq!(sought, [false, true, true]);
}

#[test]
fn a_change_the_display_refuses_after_it_said_yes_leaves_the_lit_screen_as_it_is() {
    let (mut rig, start) = tight();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| !asked_since(rig, start).is_empty());
    rig.fake.give_room(Some(load(at(1920, 1080, 60))));
    rig.drain();
    later(&mut rig, 1);
    let first: Vec<Step> = steps_since(&rig, start)
        .into_iter()
        .filter(|step| matches!(step, Step::Light(FIRST, _)))
        .collect();
    assert_eq!(
        first,
        [
            Step::Light(FIRST, at(3840, 2160, 60)),
            Step::Light(FIRST, at(2560, 1440, 60)),
        ]
    );
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), None);
}

#[test]
fn a_monitor_that_fits_nowhere_even_after_room_was_made_gets_no_second_search() {
    let (mut rig, start) = tight();
    rig.fake.find_no_room_to_light(SECOND);
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    later(&mut rig, 10);
    assert_eq!(asked_since(&rig, start).len(), 1);
    let changes: Vec<Step> = steps_since(&rig, start)
        .into_iter()
        .filter(|step| {
            *step == Step::Light(FIRST, at(2560, 1440, 60))
                || *step == Step::Light(FIRST, at(3840, 2160, 30))
        })
        .collect();
    assert_eq!(
        changes,
        [
            Step::Light(FIRST, at(2560, 1440, 60)),
            Step::Light(FIRST, at(3840, 2160, 30)),
        ]
    );
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), None);
}

#[test]
fn no_room_is_looked_for_while_a_monitor_is_put_aside_and_a_retry_asked_for_looks_again() {
    let (mut rig, start) = tight();
    rig.fake.refuse_lighting(SECOND);
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    later(&mut rig, 6);
    let aside = *rig.model.outputs().keys().max().unwrap();
    assert!(rig.model.quarantined(aside));

    rig.fake.clear_faults();
    later(&mut rig, 3);
    assert!(rig.model.quarantined(aside));
    assert!(asked_since(&rig, start).is_empty());
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), None);
    assert_eq!(rig.settle(), Ok(()));

    rig.inject(Event::Retry);
    settled(&mut rig);
    assert_eq!(asked_since(&rig, start).len(), 1);
    assert_eq!(shown(&rig, FIRST), Some(at(2560, 1440, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
}

#[test]
fn another_monitor_that_takes_the_room_first_does_not_cost_the_one_it_was_made_for_its_search() {
    let room = load(at(2560, 1440, 60)) + load(at(1280, 720, 60));
    let mut rig = desk(room, vec![big(), small(), vec![at(1280, 720, 60)]]);
    plugged(&mut rig, FIRST);
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    assert!(rig.fake.plug(THIRD, MonitorId(3)));
    turns_until(&mut rig, |rig| {
        steps_since(rig, start).last() == Some(&Step::Light(FIRST, at(3840, 2160, 60)))
    });
    rig.fake.fail_next();
    turns_until(&mut rig, |rig| {
        steps_since(rig, start).last() == Some(&Step::Light(FIRST, at(2560, 1440, 60)))
    });
    assert_eq!(
        steps_since(&rig, start).get(3..),
        Some(
            &[
                Step::Light(SECOND, at(1280, 720, 60)),
                Step::Ask(THIRD, at(1280, 720, 60), FIRST, at(2560, 1440, 60)),
                Step::Light(FIRST, at(2560, 1440, 60)),
            ][..]
        )
    );
    rig.wait(100);
    rig.turn(1);
    assert_eq!(
        steps_since(&rig, start).last(),
        Some(&Step::Light(SECOND, at(1280, 720, 60)))
    );

    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
    assert_eq!(shown(&rig, THIRD), Some(at(1280, 720, 60)));
    assert_eq!(
        asked_since(&rig, start),
        vec![
            Step::Ask(THIRD, at(1280, 720, 60), FIRST, at(2560, 1440, 60)),
            Step::Ask(THIRD, at(1280, 720, 60), FIRST, at(1920, 1080, 60)),
        ]
    );
}

#[test]
fn a_look_that_sees_something_new_right_after_room_was_made_does_not_cost_the_new_monitor_its_search()
 {
    let room = load(at(2560, 1440, 60)) + load(at(1280, 720, 60));
    let mut rig = desk(room, vec![big(), small(), small()]);
    plugged(&mut rig, FIRST);
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| !asked_since(rig, start).is_empty());
    assert!(rig.fake.plug(ConnectorId(4), MonitorId(3)));
    turns_until(&mut rig, |rig| {
        shown(rig, FIRST) == Some(at(2560, 1440, 60))
    });
    turns_until(&mut rig, |rig| {
        shown(rig, FIRST) == Some(at(3840, 2160, 30))
    });
    assert_eq!(shown(&rig, SECOND), None);

    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(2560, 1440, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
    assert_eq!(asked_since(&rig, start).len(), 2);
}

#[test]
fn a_monitor_whose_modes_run_out_while_room_is_looked_for_another_waits_its_turn() {
    let room = load(at(2560, 1440, 60)) + load(at(1280, 720, 60));
    let mut rig = desk(room, vec![big(), small(), vec![at(1280, 720, 60)]]);
    plugged(&mut rig, FIRST);
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    assert!(rig.fake.plug(THIRD, MonitorId(3)));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(
        asked_since(&rig, start),
        vec![Step::Ask(
            THIRD,
            at(1280, 720, 60),
            FIRST,
            at(2560, 1440, 60)
        )]
    );
    assert_eq!(shown(&rig, THIRD), Some(at(1280, 720, 60)));
    assert_eq!(shown(&rig, SECOND), None);

    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1280, 720, 60)));
    assert_eq!(shown(&rig, THIRD), Some(at(1280, 720, 60)));
    assert_eq!(
        asked_since(&rig, start).get(1..),
        Some(
            &[Step::Ask(
                SECOND,
                at(1280, 720, 60),
                FIRST,
                at(1920, 1080, 60)
            )][..]
        )
    );
}

#[test]
fn a_lit_screen_whose_link_breaks_while_the_display_is_asked_about_it_does_not_give_way() {
    let mut rig = desk(load(at(3840, 2160, 30)) + 1, vec![big(), small()]);
    plugged(&mut rig, FIRST);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| {
        steps_since(rig, start).last() == Some(&Step::Light(SECOND, at(1280, 720, 60)))
    });
    assert!(rig.fake.break_link(FIRST));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(
        steps_since(&rig, start).get(3..),
        Some(
            &[
                Step::Ask(SECOND, at(1280, 720, 60), FIRST, at(2560, 1440, 60)),
                Step::Ask(SECOND, at(1280, 720, 60), FIRST, at(1920, 1080, 60)),
                Step::Light(FIRST, at(3840, 2160, 60)),
                Step::Light(FIRST, at(3840, 2160, 30)),
            ][..]
        )
    );
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), None);

    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
    assert_eq!(asked_since(&rig, start).len(), 4);
}

#[test]
fn a_monitor_that_is_unplugged_while_room_is_looked_for_it_leaves_the_search_to_the_next_one() {
    let room = load(at(2560, 1440, 60)) + load(at(1280, 720, 60));
    let mut rig = desk(room, vec![big(), small(), small()]);
    plugged(&mut rig, FIRST);
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| !asked_since(rig, start).is_empty());
    assert!(rig.fake.unplug(SECOND));
    rig.fake.reorder(0, 1);
    rig.turn(1);
    rig.fake.reorder(0, 1);
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);

    plugged(&mut rig, THIRD);
    assert_eq!(shown(&rig, FIRST), Some(at(2560, 1440, 60)));
    assert_eq!(shown(&rig, THIRD), Some(at(1280, 720, 60)));
}

#[test]
fn a_screen_that_goes_dark_in_the_middle_of_the_search_ends_it() {
    let room = load(at(3840, 2160, 30)) + load(at(1280, 720, 60)) + 1;
    let mut rig = desk(room, vec![big(), small(), small()]);
    plugged(&mut rig, FIRST);
    plugged(&mut rig, THIRD);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, THIRD), Some(at(1280, 720, 60)));
    let crtc = rig
        .model
        .published()
        .iter()
        .find(|p| p.connector == THIRD)
        .map(|p| p.crtc)
        .expect("the third screen is lit");
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| !asked_since(rig, start).is_empty());
    rig.inject(Event::Stalled { crtc });
    rig.wait(100);
    turns_until(&mut rig, |rig| {
        steps_since(rig, start).last() == Some(&Step::Other)
    });
    rig.fake.fail_next();
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(
        asked_since(&rig, start),
        vec![Step::Ask(
            SECOND,
            at(1280, 720, 60),
            FIRST,
            at(2560, 1440, 60)
        )]
    );
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), None);

    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, THIRD), Some(at(1280, 720, 60)));
}

fn roomy() -> (Rig, usize) {
    let mut rig = desk(load(at(3840, 2160, 60)), vec![big(), small()]);
    plugged(&mut rig, FIRST);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 60)));
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| !asked_since(rig, start).is_empty());
    assert_eq!(
        asked_since(&rig, start),
        vec![Step::Ask(
            SECOND,
            at(1280, 720, 60),
            FIRST,
            at(3840, 2160, 30)
        )]
    );
    (rig, start)
}

fn seen_before_the_answer(rig: &mut Rig) {
    rig.fake.reorder(0, 1);
    rig.turn(1);
    rig.fake.reorder(0, 1);
    rig.turn(1);
    rig.turn(1);
}

#[test]
fn a_yes_about_a_mode_the_lit_screen_no_longer_has_at_that_rung_lowers_nothing() {
    let (mut rig, start) = roomy();
    let other = vec![at(3840, 2160, 60), at(2560, 1440, 60), at(1920, 1080, 60)];
    assert!(rig.fake.offer(MonitorId(1), other));
    seen_before_the_answer(&mut rig);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let steps = steps_since(&rig, start);
    assert!(
        !steps
            .iter()
            .any(|step| matches!(step, Step::Light(FIRST, _))),
        "{steps:?}"
    );
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 60)));

    settled(&mut rig);
    let steps = steps_since(&rig, start);
    let lowered = steps
        .iter()
        .position(|step| *step == Step::Light(FIRST, at(2560, 1440, 60)));
    let asked = steps
        .iter()
        .position(|step| *step == Step::Ask(SECOND, at(1280, 720, 60), FIRST, at(2560, 1440, 60)));
    assert!(asked.is_some() && asked < lowered, "{steps:?}");
    assert_eq!(shown(&rig, FIRST), Some(at(2560, 1440, 60)));
    assert!(
        !steps.contains(&Step::Light(FIRST, at(3840, 2160, 30))),
        "{steps:?}"
    );
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
}

#[test]
fn a_yes_about_a_rung_the_lit_screen_lost_does_not_keep_the_search_open_for_good() {
    let (mut rig, start) = roomy();
    assert!(rig.fake.offer(MonitorId(1), vec![at(3840, 2160, 60)]));
    seen_before_the_answer(&mut rig);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    later(&mut rig, 3);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 60)));
    assert_eq!(shown(&rig, SECOND), None);
    assert_eq!(asked_since(&rig, start).len(), 1);

    assert!(rig.fake.offer(MonitorId(1), big()));
    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
}

#[test]
fn a_no_about_modes_the_lit_screen_no_longer_has_is_not_taken_for_an_answer() {
    let narrow = vec![at(3840, 2160, 60), at(3840, 2160, 59)];
    let mut rig = desk(load(at(3840, 2160, 60)), vec![narrow, small()]);
    plugged(&mut rig, FIRST);
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| !asked_since(rig, start).is_empty());
    assert!(rig.fake.offer(MonitorId(1), big()));
    seen_before_the_answer(&mut rig);
    assert_eq!(rig.problems(), NO_PROBLEMS);

    settled(&mut rig);
    let steps = steps_since(&rig, start);
    assert!(
        !steps.contains(&Step::Light(FIRST, at(2560, 1440, 60))),
        "{steps:?}"
    );
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
}

#[test]
fn a_yes_that_comes_after_the_new_monitor_lost_its_free_crtc_lowers_nothing() {
    let (mut rig, start) = roomy();
    let held = rig
        .model
        .published()
        .iter()
        .find(|p| p.connector == FIRST)
        .map(|p| p.crtc)
        .expect("the first screen is lit");
    assert!(rig.fake.route(SECOND, vec![held]));
    seen_before_the_answer(&mut rig);
    later(&mut rig, 3);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let steps = steps_since(&rig, start);
    assert!(
        !steps
            .iter()
            .any(|step| matches!(step, Step::Light(FIRST, _))),
        "{steps:?}"
    );
    assert_eq!(asked_since(&rig, start).len(), 1);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 60)));

    assert!(rig.fake.route(SECOND, (0..3).map(CrtcId).collect()));
    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
}

#[test]
fn a_lower_mode_that_a_screen_gets_after_it_was_asked_about_is_asked_about_too() {
    let first = vec![at(1920, 1080, 60), at(1920, 1080, 59)];
    let third = vec![at(3840, 2160, 60), at(3840, 2160, 59)];
    let room = load(at(3840, 2160, 60)) + load(at(1920, 1080, 60));
    let mut rig = desk(room, vec![first, small(), third]);
    plugged(&mut rig, FIRST);
    plugged(&mut rig, THIRD);
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| asked_since(rig, start).len() == 2);
    assert_eq!(
        asked_since(&rig, start),
        vec![
            Step::Ask(SECOND, at(1280, 720, 60), THIRD, at(3840, 2160, 59)),
            Step::Ask(SECOND, at(1280, 720, 60), FIRST, at(1920, 1080, 59)),
        ]
    );
    assert!(rig.fake.offer(MonitorId(3), big()));
    seen_before_the_answer(&mut rig);
    assert_eq!(rig.problems(), NO_PROBLEMS);

    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(1920, 1080, 60)));
    assert_eq!(shown(&rig, THIRD), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
}

#[test]
fn a_yes_about_a_screen_that_is_being_set_up_again_lowers_nothing() {
    let (mut rig, start) = roomy();
    let crtc = rig
        .model
        .published()
        .iter()
        .find(|p| p.connector == FIRST)
        .map(|p| p.crtc)
        .expect("the first screen is lit");
    rig.inject(Event::Stalled { crtc });
    rig.turn(1);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    let steps = steps_since(&rig, start);
    assert!(
        !steps
            .iter()
            .any(|step| matches!(step, Step::Light(FIRST, _))),
        "{steps:?}"
    );

    let step = Config::default().rescan_every / 10;
    for _ in 0..400 {
        if shown(&rig, SECOND).is_some() {
            break;
        }
        rig.wait(step);
        rig.turn(1);
    }
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    settled(&mut rig);
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
}

#[test]
fn a_search_that_waits_for_the_only_lit_screen_does_not_end_as_a_no_when_that_screen_goes_dark() {
    let mut rig = desk(load(at(3840, 2160, 60)), vec![big(), small()]);
    plugged(&mut rig, FIRST);
    let crtc = rig
        .model
        .published()
        .iter()
        .find(|p| p.connector == FIRST)
        .map(|p| p.crtc)
        .expect("the first screen is lit");
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| {
        steps_since(rig, start).last() == Some(&Step::Light(SECOND, at(1280, 720, 60)))
    });
    rig.inject(Event::Stalled { crtc });
    rig.turn(1);
    assert!(asked_since(&rig, start).is_empty());

    settled(&mut rig);
    assert_eq!(shown(&rig, FIRST), Some(at(3840, 2160, 30)));
    assert_eq!(shown(&rig, SECOND), Some(at(1920, 1080, 60)));
}

#[test]
fn a_monitor_unplugged_while_its_question_is_never_answered_is_gone_when_the_wait_ends() {
    let config = Config::default();
    let (mut rig, start) = tight();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| {
        steps_since(rig, start).last() == Some(&Step::Light(SECOND, at(1280, 720, 60)))
    });
    rig.fake.drop_next();
    rig.drain();
    assert_eq!(asked_since(&rig, start).len(), 1);
    assert!(rig.fake.unplug(SECOND));
    rig.drain();
    assert_eq!(rig.problems(), NO_PROBLEMS);
    rig.wait(config.command_timeout);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(rig.model.broken(), None);
    assert!(
        rig.model
            .outputs()
            .values()
            .all(|output| output.connector != SECOND)
    );
    settled(&mut rig);
}

#[test]
fn no_question_is_asked_while_another_lit_screen_is_being_set_up_again() {
    let room = load(at(3840, 2160, 30)) + load(at(1280, 720, 60)) + 1;
    let mut rig = desk(room, vec![big(), small(), small()]);
    plugged(&mut rig, FIRST);
    plugged(&mut rig, THIRD);
    let crtc = rig
        .model
        .published()
        .iter()
        .find(|p| p.connector == THIRD)
        .map(|p| p.crtc)
        .expect("the third screen is lit");
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| !asked_since(rig, start).is_empty());
    rig.inject(Event::Stalled { crtc });
    rig.turn(1);
    assert_eq!(rig.problems(), NO_PROBLEMS);
    assert_eq!(
        asked_since(&rig, start),
        vec![Step::Ask(
            SECOND,
            at(1280, 720, 60),
            FIRST,
            at(2560, 1440, 60)
        )]
    );

    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 3);
}

#[test]
fn a_vt_switch_while_the_search_waits_for_calm_screens_does_not_cost_the_monitor_its_search() {
    let room = load(at(3840, 2160, 60)) + load(at(1920, 1080, 60));
    let mut rig = desk(room, vec![big(), small(), small()]);
    plugged(&mut rig, FIRST);
    plugged(&mut rig, THIRD);
    let crtc = rig
        .model
        .published()
        .iter()
        .find(|p| p.connector == THIRD)
        .map(|p| p.crtc)
        .expect("the third screen is lit");
    let start = rig.sent.len();
    assert!(rig.fake.plug(SECOND, MonitorId(2)));
    turns_until(&mut rig, |rig| {
        steps_since(rig, start).last() == Some(&Step::Light(SECOND, at(1280, 720, 60)))
    });
    rig.inject(Event::Stalled { crtc });
    rig.turn(1);
    assert!(asked_since(&rig, start).is_empty());
    rig.fake.pause();
    rig.turn(1);
    rig.fake.resume();
    settled(&mut rig);
    assert_eq!(rig.model.published().len(), 3);
}

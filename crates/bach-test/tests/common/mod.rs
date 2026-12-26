use bach_model::{Config, ConnectorId, CrtcId, Event, MonitorId};
use bach_test::{Fake, Rig};
use proptest::prelude::*;

pub const MONITORS: u32 = 5;
pub const BROKEN_SCREENS_GET: u64 = 60_000;

#[derive(Clone, Debug)]
pub enum Step {
    Plug(u32, u32),
    Unplug(u32),
    Swap(u32, u32),
    Nap(u32, u32, bool, bool),
    Retune(u32),
    Pause,
    Resume,
    Turn(usize),
    Wait(u64),
    Drop,
    Duplicate,
    Fail,
    Stall,
    Release,
    Reorder(usize, usize),
    Replay(usize),
    Refuse(u32),
    Silence(u32),
    BreakLink(u32),
    KeepLinkBroken(u32),
    ReplaceCard,
    FrameStall(u32),
    Retry,
    Break,
    Standby,
    Rouse,
}

pub fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (0..4u32, 0..MONITORS).prop_map(|(c, m)| Step::Plug(c, m)),
        2 => (0..4u32).prop_map(Step::Unplug),
        1 => (0..4u32, 0..MONITORS).prop_map(|(c, m)| Step::Swap(c, m)),
        1 => (0..4u32, 0..MONITORS, any::<bool>(), any::<bool>())
            .prop_map(|(c, m, plug, notice)| Step::Nap(c, m, plug, notice)),
        3 => (0..MONITORS).prop_map(Step::Retune),
        1 => Just(Step::Pause),
        1 => Just(Step::Resume),
        6 => (0..4usize).prop_map(Step::Turn),
        2 => (0..3_000u64).prop_map(Step::Wait),
        1 => Just(Step::Drop),
        1 => Just(Step::Duplicate),
        1 => Just(Step::Fail),
        1 => Just(Step::Stall),
        1 => Just(Step::Release),
        1 => (0..8usize, 0..8usize).prop_map(|(a, b)| Step::Reorder(a, b)),
        1 => (0..16usize).prop_map(Step::Replay),
        1 => (0..4u32).prop_map(Step::Refuse),
        1 => (0..4u32).prop_map(Step::Silence),
        2 => (0..4u32).prop_map(Step::BreakLink),
        1 => (0..4u32).prop_map(Step::KeepLinkBroken),
        1 => Just(Step::ReplaceCard),
        1 => (0..4u32).prop_map(Step::FrameStall),
        1 => Just(Step::Retry),
        1 => Just(Step::Break),
        1 => Just(Step::Standby),
        1 => Just(Step::Rouse),
    ]
}

pub fn config() -> impl Strategy<Value = Config> {
    (
        1_000u64..=5_000,
        200u64..=2_500,
        200u64..=2_500,
        50u64..=300,
        0u32..=5,
    )
        .prop_map(
            |(rescan_every, command_timeout, scan_timeout, first_backoff, quick_retries)| Config {
                rescan_every,
                command_timeout,
                scan_timeout,
                first_backoff,
                quick_retries,
            },
        )
}

pub fn connector(fake: &Fake, index: u32) -> ConnectorId {
    let count = u32::try_from(fake.connector_count()).unwrap_or(1).max(1);
    ConnectorId(1 + index % count)
}

pub fn apply(rig: &mut Rig, step: &Step) {
    match *step {
        Step::Plug(c, m) => {
            let c = connector(&rig.fake, c);
            rig.fake.plug(c, MonitorId(1 + m));
        }
        Step::Unplug(c) => {
            let c = connector(&rig.fake, c);
            rig.fake.unplug(c);
        }
        Step::Swap(c, m) => {
            let c = connector(&rig.fake, c);
            rig.fake.unplug(c);
            rig.fake.plug(c, MonitorId(1 + m));
        }
        Step::Nap(c, m, plug, notice) => {
            let c = connector(&rig.fake, c);
            rig.nap(notice, |fake| {
                fake.unplug(c);
                if plug {
                    fake.plug(c, MonitorId(1 + m));
                }
            });
        }
        Step::Retune(m) => {
            rig.fake.retune(MonitorId(1 + m));
        }
        Step::Pause => rig.fake.pause(),
        Step::Resume => rig.fake.resume(),
        Step::Turn(n) => rig.turn(n),
        Step::Wait(ms) => rig.wait(ms),
        Step::Drop => rig.fake.drop_next(),
        Step::Duplicate => rig.fake.duplicate_next(),
        Step::Fail => rig.fake.fail_next(),
        Step::Stall => rig.fake.stall_next(),
        Step::Release => rig.fake.release_stalled(),
        Step::Reorder(a, b) => rig.fake.reorder(a, b),
        Step::Replay(k) => rig.fake.replay(k),
        Step::Refuse(c) => {
            let c = connector(&rig.fake, c);
            rig.fake.refuse_lighting(c);
        }
        Step::Silence(c) => {
            let c = connector(&rig.fake, c);
            rig.fake.never_answer_lighting(c);
        }
        Step::BreakLink(c) => {
            let c = connector(&rig.fake, c);
            rig.fake.break_link(c);
        }
        Step::KeepLinkBroken(c) => {
            let c = connector(&rig.fake, c);
            rig.fake.keep_link_broken(c);
        }
        Step::ReplaceCard => rig.fake.replace_card(),
        Step::FrameStall(crtc) => rig.inject(Event::Stalled { crtc: CrtcId(crtc) }),
        Step::Retry => rig.inject(Event::Retry),
        Step::Break => rig.inject(Event::Broken),
        Step::Standby => rig.inject(Event::Standby),
        Step::Rouse => rig.inject(Event::Roused),
    }
}

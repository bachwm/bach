mod common;

use std::collections::VecDeque;

use bach_model::{Config, MonitorId};
use bach_test::{Rig, sample};
use common::{BROKEN_SCREENS_GET, MONITORS, Step, apply, config, connector, step};
use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::TestRunner;

const STEPS: usize = 100_000;
const SETTLE_EVERY: usize = 100;
const SWITCH_EVERY: usize = 1_000;
const REMEMBERED: usize = 32;
const CRTCS: u32 = 2;
const PORTS: [u8; 4] = [0b11, 0b01, 0b11, 0b10];

fn draw<S: Strategy>(strategy: &S, runner: &mut TestRunner) -> Option<S::Value> {
    strategy.new_tree(runner).ok().map(|tree| tree.current())
}

fn verdict(rig: &Rig, what: &str, at: usize, result: Result<(), String>, last: &VecDeque<Step>) {
    assert!(
        rig.problems().is_empty() && result.is_ok(),
        "{what} after step {at}: {result:?} {:?}; the last steps were {last:?}",
        rig.problems()
    );
}

#[test]
fn a_hundred_thousand_random_steps_in_one_run_keep_every_invariant() {
    let mut runner = TestRunner::deterministic();
    let config = if draw(&proptest::bool::ANY, &mut runner).expect("a coin") {
        Config::default()
    } else {
        draw(&config(), &mut runner).expect("a configuration")
    };
    let mut fake = sample::fake(CRTCS, &PORTS);
    for m in 0..MONITORS {
        let c = connector(&fake, m);
        fake.plug(c, MonitorId(1 + m));
    }
    let mut rig = Rig::new(fake, config);
    let mut last = VecDeque::with_capacity(REMEMBERED);
    let steps = step();

    for i in 0..STEPS {
        let next = draw(&steps, &mut runner).expect("a step");
        apply(&mut rig, &next);
        if last.len() == REMEMBERED {
            last.pop_front();
        }
        last.push_back(next);
        verdict(&rig, "a step", i, Ok(()), &last);

        if (i + 1) % SETTLE_EVERY == 0 {
            let healthy = rig.settle_around_broken_screens(BROKEN_SCREENS_GET);
            verdict(&rig, "settling around broken screens", i, healthy, &last);
            let settled = rig.settle();
            verdict(&rig, "settling", i, settled, &last);
        }
        if (i + 1) % SWITCH_EVERY == 0 {
            rig.fake.pause();
            let relit = rig.settle();
            verdict(&rig, "coming back from a VT switch", i, relit, &last);
            let best = rig.lit_as_many_as_possible();
            verdict(&rig, "lighting as many as possible", i, best, &last);
        }
    }

    let outputs = rig.model.outputs().len();
    let bound = rig.fake.connector_count();
    assert!(
        outputs <= bound,
        "{outputs} outputs are left after the run, more than the {bound} connectors"
    );
}

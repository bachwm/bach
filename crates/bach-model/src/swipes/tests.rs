use super::*;

const THREE: BindingId = BindingId(1);
const FOUR: BindingId = BindingId(2);
const PAD: DeviceId = DeviceId(7);
const OTHER: DeviceId = DeviceId(8);

fn told(swipes: &mut Swipes) -> Vec<Swiped> {
    let mut news = swipes.news();
    news.retain(|one| !matches!(one, Swiped::Passed(..)));
    news
}

fn bound() -> Swipes {
    let mut swipes = Swipes::new();
    swipes.bind(THREE, 3).unwrap();
    swipes.bind(FOUR, 4).unwrap();
    swipes.stage(THREE, true);
    swipes.stage(FOUR, true);
    swipes.land();
    swipes
}

fn moved(swipes: &mut Swipes, device: DeviceId, (dx, dy): (f64, f64), now: u64) -> bool {
    swipes.moved(device, (steps(dx), steps(dy)), now)
}

fn begins(swipes: &mut Swipes, device: DeviceId, fingers: u32, now: u64) -> bool {
    let heard_by = swipes.heard_by(fingers);
    heard_by.is_some_and(|binding| swipes.begin(device, binding, now))
}

#[test]
fn only_three_or_four_fingers_may_be_bound_and_each_once() {
    let mut swipes = Swipes::new();
    assert_eq!(swipes.bind(THREE, 2), Err(Refused::Fingers));
    assert_eq!(swipes.bind(THREE, 5), Err(Refused::Fingers));
    swipes.bind(THREE, 3).unwrap();
    assert_eq!(swipes.bind(FOUR, 3), Err(Refused::Taken));
    swipes.unbind(THREE);
    swipes.bind(FOUR, 3).unwrap();
}

#[test]
fn a_swipe_starts_only_for_an_enabled_binding_once_its_change_lands() {
    let mut swipes = Swipes::new();
    swipes.bind(THREE, 3).unwrap();
    assert!(!begins(&mut swipes, PAD, 3, 0));
    swipes.stage(THREE, true);
    assert!(!begins(&mut swipes, PAD, 3, 0));
    swipes.land();
    assert!(!begins(&mut swipes, PAD, 4, 0));
    assert!(begins(&mut swipes, PAD, 3, 0));
    assert!(swipes.swiping());
    swipes.stage(THREE, false);
    swipes.land();
    assert!(moved(&mut swipes, PAD, (1.0, 0.0), 0));
    assert_eq!(
        told(&mut swipes),
        [Swiped::Began(THREE), Swiped::Moved(THREE, 256, 0)]
    );
    swipes.end(PAD, false, 0);
    assert_eq!(told(&mut swipes), [Swiped::Ended(THREE, false)]);
    assert!(!begins(&mut swipes, PAD, 3, 0));
}

#[test]
fn the_whole_distance_since_the_start_is_told_once_each_time_it_changed() {
    let mut swipes = bound();
    assert!(begins(&mut swipes, PAD, 4, 0));
    assert!(swipes.waits());
    moved(&mut swipes, PAD, (10.5, -3.0), 0);
    moved(&mut swipes, PAD, (0.25, 1.0), 0);
    assert_eq!(
        told(&mut swipes),
        [Swiped::Began(FOUR), Swiped::Moved(FOUR, 2752, -512)]
    );
    assert!(!swipes.waits());
    assert!(!moved(&mut swipes, PAD, (0.0, 0.0), 0));
    assert!(swipes.news().is_empty());
    assert!(moved(&mut swipes, PAD, (-10.75, 2.0), 0));
    swipes.end(PAD, true, 0);
    assert_eq!(
        told(&mut swipes),
        [Swiped::Moved(FOUR, 0, 0), Swiped::Ended(FOUR, true)]
    );
    assert!(!swipes.waits());
    assert!(swipes.news().is_empty());
}

#[test]
fn one_swipe_at_a_time_and_a_new_one_may_follow_an_end_not_yet_told() {
    let mut swipes = bound();
    assert!(begins(&mut swipes, PAD, 3, 0));
    assert!(!begins(&mut swipes, PAD, 4, 0));
    swipes.end(PAD, false, 0);
    assert!(!swipes.swiping());
    swipes.end(PAD, true, 0);
    assert!(begins(&mut swipes, PAD, 4, 0));
    moved(&mut swipes, PAD, (1.0, 0.0), 0);
    assert_eq!(
        told(&mut swipes),
        [
            Swiped::Began(THREE),
            Swiped::Ended(THREE, false),
            Swiped::Began(FOUR),
            Swiped::Moved(FOUR, 256, 0)
        ]
    );
    moved(&mut swipes, PAD, (1.0, 0.0), 0);
    swipes.end(PAD, false, 0);
    assert_eq!(
        told(&mut swipes),
        [Swiped::Moved(FOUR, 512, 0), Swiped::Ended(FOUR, false)]
    );
}

#[test]
fn at_most_four_ended_swipes_wait_to_be_told() {
    let mut swipes = bound();
    for _ in 0..ENDED_MOST {
        assert!(begins(&mut swipes, PAD, 3, 0));
        swipes.end(PAD, false, 0);
    }
    assert!(!begins(&mut swipes, PAD, 3, 0));
    assert!(!swipes.swiping());
    assert_eq!(told(&mut swipes).len(), 2 * ENDED_MOST);
    assert!(begins(&mut swipes, PAD, 3, 0));
}

#[test]
fn only_the_touchpad_that_began_a_swipe_moves_or_ends_it() {
    let mut swipes = bound();
    assert!(begins(&mut swipes, PAD, 3, 0));
    assert!(!begins(&mut swipes, OTHER, 4, 0));
    moved(&mut swipes, OTHER, (9.0, 9.0), 0);
    swipes.end(OTHER, true, 0);
    assert!(swipes.swiping());
    swipes.gone(OTHER);
    assert!(swipes.swiping());
    moved(&mut swipes, PAD, (1.0, 0.0), 0);
    assert_eq!(
        told(&mut swipes),
        [Swiped::Began(THREE), Swiped::Moved(THREE, 256, 0)]
    );
    assert!(swipes.gone(PAD));
    assert!(!swipes.swiping());
    assert_eq!(told(&mut swipes), [Swiped::Ended(THREE, true)]);
}

#[test]
fn a_cancel_ends_the_swipe_that_runs_from_any_touchpad() {
    let mut swipes = bound();
    assert!(!swipes.cancel());
    assert!(begins(&mut swipes, OTHER, 4, 0));
    assert!(swipes.cancel());
    assert!(!swipes.swiping());
    assert_eq!(
        told(&mut swipes),
        [Swiped::Began(FOUR), Swiped::Ended(FOUR, true)]
    );
}

#[test]
fn a_huge_or_broken_distance_neither_overflows_nor_panics() {
    let mut swipes = bound();
    begins(&mut swipes, PAD, 3, 0);
    moved(&mut swipes, PAD, (f64::MAX, f64::NAN), 0);
    moved(&mut swipes, PAD, (f64::MAX, f64::NEG_INFINITY), 0);
    assert_eq!(
        told(&mut swipes),
        [
            Swiped::Began(THREE),
            Swiped::Moved(THREE, i32::MAX, i32::MIN)
        ]
    );
}

#[test]
fn a_binding_destroyed_during_its_swipe_takes_the_swipe_with_it() {
    let mut swipes = bound();
    begins(&mut swipes, PAD, 3, 0);
    swipes.unbind(THREE);
    assert!(!swipes.waits());
    assert!(swipes.news().is_empty());
    assert!(begins(&mut swipes, PAD, 4, 0));
    swipes.end(PAD, false, 0);
    swipes.unbind(FOUR);
    assert!(!swipes.waits());
    assert!(swipes.news().is_empty());
    swipes.reset();
    assert!(!swipes.waits());
    assert!(!begins(&mut swipes, PAD, 4, 0));
}

fn passed(swipes: &mut Swipes) -> Vec<(u32, i32)> {
    let passed = |one: &Swiped| match one {
        Swiped::Passed(_, passed) => Some((passed.after, passed.at.0 / 256)),
        _ => None,
    };
    swipes.news().iter().filter_map(passed).collect()
}

#[test]
fn every_step_on_the_way_is_told_once_with_its_time_since_the_start() {
    let mut swipes = bound();
    begins(&mut swipes, PAD, 3, 5000);
    moved(&mut swipes, PAD, (3.0, 1.0), 5008);
    moved(&mut swipes, PAD, (0.0, 0.0), 5010);
    moved(&mut swipes, PAD, (4.0, 0.0), 5016);
    let step = |after, at| Swiped::Passed(THREE, Passed { after, at });
    assert_eq!(
        swipes.news(),
        [
            Swiped::Began(THREE),
            step(8, (768, 256)),
            step(16, (1792, 256)),
            Swiped::Moved(THREE, 1792, 256)
        ]
    );
    moved(&mut swipes, PAD, (-2.0, 0.0), 5024);
    moved(&mut swipes, PAD, (2.0, 0.0), 5032);
    assert!(swipes.waits());
    assert_eq!(passed(&mut swipes), [(24, 5), (32, 7)]);
    assert!(!swipes.waits());
    swipes.end(PAD, false, 5100);
    assert_eq!(
        swipes.news(),
        [step(100, (1792, 256)), Swiped::Ended(THREE, false)]
    );
}

#[test]
fn a_swipe_that_bach_cancels_has_no_last_step() {
    for unplugged in [true, false] {
        let mut swipes = bound();
        begins(&mut swipes, PAD, 3, 10);
        moved(&mut swipes, PAD, (3.0, 0.0), 20);
        if unplugged {
            swipes.gone(PAD);
        } else {
            swipes.cancel();
        }
        assert_eq!(passed(&mut swipes), [(10, 3)]);
    }
}

#[test]
fn of_too_many_steps_the_first_and_the_last_are_kept() {
    let mut swipes = bound();
    begins(&mut swipes, PAD, 3, 0);
    for at in 1..=1000 {
        moved(&mut swipes, PAD, (1.0, 0.0), at);
    }
    let told = passed(&mut swipes);
    assert_eq!(told.len(), PASSED_MOST);
    let half = i32::try_from(PASSED_MOST / 2).unwrap();
    let kept = (1..=half).chain(1001 - half..=1000);
    let kept: Vec<_> = kept.map(|at| (at.cast_unsigned(), at)).collect();
    assert_eq!(told, kept);
}

#[test]
fn a_swipe_for_a_binding_that_is_gone_goes_to_no_other() {
    let mut swipes = Swipes::new();
    swipes.bind(BindingId(1), 3).unwrap();
    swipes.stage(BindingId(1), true);
    swipes.land();
    assert_eq!(swipes.heard_by(3), Some(BindingId(1)));
    swipes.unbind(BindingId(1));
    swipes.bind(BindingId(2), 3).unwrap();
    assert_eq!(swipes.heard_by(3), None);
    swipes.stage(BindingId(2), true);
    swipes.land();
    assert!(!swipes.begin(PAD, BindingId(1), 0));
    assert!(!swipes.waits());
    assert!(swipes.begin(PAD, BindingId(2), 0));
}

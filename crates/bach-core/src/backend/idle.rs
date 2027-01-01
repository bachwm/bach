use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use bach_config::Settings;

use crate::control::{Holder, Overdue, Touch, What};

pub const MINUTES: u64 = 10;
const DARK_WHILE_LOCKED: Duration = Duration::from_secs(60);
const DIM_BEFORE: Duration = Duration::from_secs(30);
const DIMS_WITHIN: Duration = Duration::from_secs(1);
const DIMMEST: u128 = 128;
const ASKS_BEFORE: Duration = Duration::from_secs(40);
const ASKS_EVERY: Duration = Duration::from_secs(60);
const APART: Duration = Duration::from_millis(500);

fn after(minutes: Option<u64>) -> Option<Duration> {
    match minutes.unwrap_or(MINUTES) {
        0 => None,
        minutes => Some(Duration::from_secs(minutes.saturating_mul(60))),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Waits {
    usual: Option<Duration>,
    on_battery: Option<Duration>,
}

impl Waits {
    pub fn of(settings: &Settings) -> Waits {
        let usual = settings.screens_off_after_minutes;
        let on_battery = settings.screens_off_on_battery_after_minutes;
        Waits {
            usual: after(usual),
            on_battery: after(on_battery.or(usual)),
        }
    }
}

struct Idle {
    waits: Waits,
    on_battery: bool,
    asked: Option<Instant>,
    since: Instant,
    unheld: Instant,
    locked: Option<Instant>,
    off: bool,
}

impl Idle {
    fn new(waits: Waits, now: Instant) -> Idle {
        Idle {
            waits,
            on_battery: false,
            asked: None,
            since: now,
            unheld: now,
            locked: None,
            off: false,
        }
    }

    fn after(&self) -> Option<Duration> {
        match self.on_battery {
            true => self.waits.on_battery,
            false => self.waits.usual,
        }
    }

    fn wait(&mut self, waits: Waits, now: Instant) {
        if waits != self.waits {
            self.waits = waits;
            self.active(now);
        }
    }

    fn active(&mut self, now: Instant) {
        self.unheld = now;
        self.held(now);
    }

    fn held(&mut self, now: Instant) {
        self.since = now;
        self.asked = None;
        self.off = false;
    }

    fn held_past(&self, now: Instant) -> Option<Duration> {
        let long = |since: Instant| now.saturating_duration_since(since);
        (self.after()).filter(|after| long(self.unheld) >= *after && long(self.since) < *after)
    }

    fn locked(&mut self, locked: bool, now: Instant) {
        if locked {
            self.locked.get_or_insert(now);
        } else if self.locked.take().is_some() {
            self.active(now);
        }
    }

    fn dark_at(&self, after: Option<Duration>) -> Option<Instant> {
        let unused = self.since.checked_add(after?)?;
        let locked = self
            .locked
            .and_then(|locked| locked.max(self.since).checked_add(DARK_WHILE_LOCKED));
        Some(locked.map_or(unused, |locked| locked.min(unused)))
    }

    fn asks_for_the_supply(&mut self, now: Instant) -> bool {
        let Waits { usual, on_battery } = self.waits;
        let lately = self.asked.is_some_and(|asked| now < asked + ASKS_EVERY);
        if usual == on_battery || self.off || lately {
            return false;
        }
        let dark = [usual, on_battery].map(|after| self.dark_at(after));
        let first = dark.into_iter().flatten().min();
        let is_near = first.is_some_and(|first| now + ASKS_BEFORE >= first);
        self.asked = is_near.then_some(now);
        is_near
    }

    fn due(&mut self, now: Instant) -> bool {
        let at = self.dark_at(self.after());
        let reached = at.is_some_and(|at| now >= at);
        if reached && !self.off {
            self.off = true;
            return true;
        }
        false
    }
}

struct Unused {
    since: Instant,
    since_boot: Option<Duration>,
}

impl Unused {
    fn new(now: Instant, boot: Option<Duration>) -> Unused {
        Unused {
            since: now,
            since_boot: boot,
        }
    }

    fn used(&mut self, now: Instant, boot: Option<Duration>) {
        *self = Unused::new(now, boot);
    }

    fn long(&self, now: Instant, boot: Option<Duration>) -> Duration {
        self.awake(now).max(self.all(boot))
    }

    fn slept(&self, now: Instant, boot: Option<Duration>) -> bool {
        self.all(boot).saturating_sub(self.awake(now)) >= APART
    }

    fn awake(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.since)
    }

    fn all(&self, boot: Option<Duration>) -> Duration {
        match (self.since_boot, boot) {
            (Some(since), Some(boot)) => boot.saturating_sub(since),
            _ => Duration::ZERO,
        }
    }
}

struct Unheld {
    unused: Unused,
    told: bool,
}

impl Unheld {
    fn new(now: Instant, boot: Option<Duration>) -> Unheld {
        Unheld {
            unused: Unused::new(now, boot),
            told: false,
        }
    }

    fn used(&mut self, now: Instant, boot: Option<Duration>) {
        *self = Unheld::new(now, boot);
    }

    fn long(&self, now: Instant, boot: Option<Duration>) -> Duration {
        self.unused.long(now, boot)
    }

    fn was_due(
        &mut self,
        lock: Option<(Duration, &Unused)>,
        lit: Option<&Idle>,
        now: Instant,
        boot: Option<Duration>,
    ) -> Option<(What, Duration)> {
        let dark = lit.and_then(|idle| idle.held_past(now));
        let was_due = match lock {
            Some((after, held)) => {
                let past = self.long(now, boot) >= after && held.long(now, boot) < after;
                let first = past.then_some(after).into_iter().chain(dark).min();
                first.map(|after| (What::Lock, after))
            }
            None => dark.map(|after| (What::Screens, after)),
        };
        let new = was_due.filter(|_| !self.told);
        self.told |= was_due.is_some();
        new
    }
}

pub type Moment = (Instant, Option<Duration>);

pub struct InUse<D> {
    screens: Idle,
    unused: Unused,
    unheld: Unheld,
    touched: (Unused, Option<(Touch, D)>),
    overdue: Option<(Unused, Overdue)>,
}

impl<D> InUse<D> {
    pub fn new(screens_wait: Waits, (now, boot): Moment) -> Self {
        Self {
            screens: Idle::new(screens_wait, now),
            unused: Unused::new(now, boot),
            unheld: Unheld::new(now, boot),
            touched: (Unused::new(now, boot), None),
            overdue: None,
        }
    }

    pub fn screens_go_off_after(&self) -> Option<Duration> {
        self.screens.after()
    }

    pub fn screens_wait(&mut self, waits: Waits, now: Instant) {
        self.screens.wait(waits, now);
    }

    pub fn asks_for_the_supply(&mut self, now: Instant) -> bool {
        self.screens.asks_for_the_supply(now)
    }

    pub fn is_on_battery(&mut self, on_battery: bool) {
        self.screens.on_battery = on_battery;
    }

    pub fn dimness(&self, lock: Option<Duration>, apps_hold: bool, at: Moment) -> u8 {
        let dark = self.screens.dark_at(self.screens.after());
        let dark = dark.map(|dark| dark.saturating_duration_since(at.0));
        let lock = lock.map(|after| after.saturating_sub(self.unused(apps_hold, at)));
        let next = dark.into_iter().chain(lock).min();
        let dim = next.map_or(Duration::ZERO, |next| DIM_BEFORE.saturating_sub(next));
        let part = dim.min(DIMS_WITHIN).as_millis() * DIMMEST / DIMS_WITHIN.as_millis();
        u8::try_from(part).unwrap_or(u8::MAX)
    }

    pub fn screens_begin_anew(&mut self, now: Instant) {
        self.screens.active(now);
    }

    pub fn screens_are_due(&mut self, now: Instant) -> bool {
        self.screens.due(now)
    }

    pub fn touched(&mut self, by: (Touch, D), (now, boot): Moment) {
        self.screens.active(now);
        self.used((now, boot));
        self.touched = (Unused::new(now, boot), Some(by));
    }

    pub fn used(&mut self, (now, boot): Moment) {
        self.unused.used(now, boot);
        self.unheld.used(now, boot);
    }

    pub fn held_on(&mut self, (now, boot): Moment) {
        self.screens.held(now);
        self.unused.used(now, boot);
    }

    pub fn locked(&mut self, by_bach: bool, locked: bool, (now, boot): Moment) {
        if locked {
            self.used((now, boot));
        }
        self.screens.locked(by_bach, now);
    }

    pub fn unused(&self, apps_hold: bool, (now, boot): Moment) -> Duration {
        match apps_hold {
            true => self.unused.long(now, boot),
            false => self.unheld.long(now, boot),
        }
    }

    pub fn slept(&self, (now, boot): Moment) -> bool {
        self.unused.slept(now, boot)
    }

    pub fn was_due(
        &mut self,
        lock: Option<Duration>,
        lit: bool,
        by: &BTreeSet<Holder>,
        (now, boot): Moment,
    ) -> Option<&Overdue> {
        let lock = lock.map(|after| (after, &self.unused));
        let screens = lit.then_some(&self.screens);
        let (what, after) = self.unheld.was_due(lock, screens, now, boot)?;
        let by = by.clone();
        let overdue = Overdue { what, after, by };
        let (_, overdue) = self.overdue.insert((Unused::new(now, boot), overdue));
        Some(overdue)
    }

    pub fn forgets_what_was_due(&mut self) {
        self.overdue = None;
    }

    pub fn overdue(&self, (now, boot): Moment) -> Option<(Duration, Overdue)> {
        let (since, overdue) = self.overdue.as_ref()?;
        Some((since.long(now, boot), overdue.clone()))
    }

    pub fn last_touch(&self, (now, boot): Moment) -> (Duration, Option<&(Touch, D)>) {
        let (since, by) = &self.touched;
        (since.long(now, boot), by.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn waits(minutes: Option<u64>) -> Waits {
        Waits::of(&Settings {
            screens_off_after_minutes: minutes,
            ..Settings::default()
        })
    }

    #[test]
    fn with_no_setting_the_screens_go_off_after_ten_minutes_and_zero_is_never() {
        assert_eq!(after(None), Some(10 * MINUTE));
        assert_eq!(after(Some(1)), Some(MINUTE));
        assert_eq!(after(Some(0)), None);
        assert_eq!(after(Some(1_440)), Some(1_440 * MINUTE));
    }

    #[test]
    fn the_screens_go_off_once_when_the_time_has_passed_and_use_starts_the_clock_again() {
        let start = Instant::now();
        let mut idle = Idle::new(waits(Some(2)), start);
        assert!(!idle.due(start + MINUTE));
        idle.active(start + MINUTE);
        assert!(!idle.due(start + 2 * MINUTE));
        assert!(idle.due(start + 3 * MINUTE));
        assert!(!idle.due(start + 4 * MINUTE));
        idle.active(start + 5 * MINUTE);
        assert!(!idle.due(start + 6 * MINUTE));
        assert!(idle.due(start + 7 * MINUTE));
    }

    #[test]
    fn the_time_without_use_goes_on_while_the_machine_sleeps() {
        let start = Instant::now();
        let boot = Duration::from_secs(9_000);
        let mut unused = Unused::new(start, Some(boot));
        assert_eq!(unused.long(start, Some(boot)), Duration::ZERO);
        let later = start + MINUTE;
        assert_eq!(unused.long(later, Some(boot + MINUTE)), MINUTE);
        assert_eq!(unused.long(later, Some(boot + 60 * MINUTE)), 60 * MINUTE);
        assert_eq!(unused.long(later, None), MINUTE);
        assert_eq!(unused.long(later, Some(boot - MINUTE)), MINUTE);
        unused.used(later, Some(boot + 60 * MINUTE));
        assert_eq!(unused.long(later, Some(boot + 60 * MINUTE)), Duration::ZERO);
        unused.used(later, None);
        assert_eq!(unused.long(later + MINUTE, Some(boot)), MINUTE);
        assert_eq!(unused.long(start, None), Duration::ZERO);
    }

    #[test]
    fn a_time_that_ran_out_in_a_sleep_is_told_from_one_that_is_looked_at_a_moment_late() {
        let start = Instant::now();
        let boot = Duration::from_secs(9_000);
        let unused = Unused::new(start, Some(boot));
        let second = Duration::from_secs(1);
        let past = 5 * MINUTE + second;
        assert!(unused.long(start + second, Some(boot + past)) >= 5 * MINUTE);
        assert!(unused.slept(start + second, Some(boot + past)));
        assert!(unused.long(start + past, Some(boot + past)) >= 5 * MINUTE);
        assert!(!unused.slept(start + past, Some(boot + past)));
        let read_late = boot + past + Duration::from_millis(20);
        assert!(!unused.slept(start + past, Some(read_late)));
        assert!(!unused.slept(start + past, Some(boot)));
        assert!(!unused.slept(start + past, None));
        assert!(!Unused::new(start, None).slept(start, Some(boot)));
    }

    #[test]
    fn what_used_the_machine_last_is_known_and_the_time_since_goes_on_in_a_sleep() {
        let start = Instant::now();
        let boot = Duration::from_secs(9_000);
        let mut in_use: InUse<&str> = InUse::new(waits(Some(0)), (start, Some(boot)));
        assert_eq!(in_use.last_touch((start, Some(boot))).1, None);
        let used = start + 3 * MINUTE;
        let by = (Touch::Key, "a keyboard");
        in_use.touched(by, (used, Some(boot + 3 * MINUTE)));
        for (at, ago) in [(3, 0), (9, 6)] {
            let told = in_use.last_touch((used, Some(boot + at * MINUTE)));
            assert_eq!(told, (ago * MINUTE, Some(&by)));
        }
    }

    struct Left {
        start: Instant,
        lock: Option<Duration>,
        in_use: InUse<()>,
    }

    const BOOT: Duration = Duration::from_secs(9_000);

    impl Left {
        fn alone(lock: Option<u64>, screens: u64) -> Left {
            let start = Instant::now();
            Left {
                start,
                lock: after(Some(lock.unwrap_or(0))),
                in_use: InUse::new(waits(Some(screens)), (start, Some(BOOT))),
            }
        }

        fn at(&self, later: Duration) -> Moment {
            (self.start + later, Some(BOOT + later))
        }

        fn used(&mut self, seconds: u64) {
            self.key(Duration::from_secs(seconds));
        }

        fn key(&mut self, later: Duration) {
            self.in_use.touched((Touch::Key, ()), self.at(later));
        }

        fn held(&mut self, seconds: u64) {
            self.in_use.held_on(self.at(Duration::from_secs(seconds)));
        }

        fn was_due(&mut self, seconds: u64) -> Option<(What, Duration)> {
            self.was_due_at(Duration::from_secs(seconds))
        }

        fn was_due_at(&mut self, later: Duration) -> Option<(What, Duration)> {
            let at = self.at(later);
            let by = BTreeSet::new();
            let overdue = self.in_use.was_due(self.lock, true, &by, at)?;
            Some((overdue.what, overdue.after))
        }
    }

    #[test]
    fn a_lock_that_an_app_put_off_was_due_when_its_minutes_were_over_also_once_the_app_stopped() {
        let mut left = Left::alone(Some(1), 10);
        left.held(40);
        assert_eq!(left.was_due(59), None);
        assert_eq!(left.was_due(60), Some((What::Lock, MINUTE)));
        assert_eq!(left.was_due(61), None, "told once");
        left.held(70);
        assert_eq!(left.was_due(130), None, "until the machine is used again");
        left.used(140);
        left.held(150);
        assert_eq!(left.was_due(199), None);
        assert_eq!(left.was_due(200), Some((What::Lock, MINUTE)));
    }

    #[test]
    fn a_key_pressed_just_after_the_minutes_were_over_still_finds_the_lock_overdue() {
        let mut left = Left::alone(Some(1), 10);
        left.held(59);
        let key = Duration::from_millis(60_100);
        assert_eq!(left.was_due_at(key), Some((What::Lock, MINUTE)));
        left.key(key);
        assert_eq!(left.was_due(61), None, "the key began the minutes anew");
        left.held(119);
        assert_eq!(left.was_due(121), Some((What::Lock, MINUTE)));
        let key = Duration::from_millis(121_500);
        assert_eq!(left.was_due_at(key), None, "the look before has told it");
    }

    #[test]
    fn a_lock_that_nobody_put_off_was_not_overdue() {
        let mut left = Left::alone(Some(1), 10);
        for seconds in [59, 60, 61, 600, 700] {
            assert_eq!(left.was_due(seconds), None, "{seconds}");
        }
        left.held(610);
        left.used(710);
        assert_eq!(left.was_due(770), None);
    }

    #[test]
    fn the_lock_is_due_with_the_dark_screens_when_those_come_first() {
        for (lock, screens) in [(5, 1), (1, 5), (1, 1)] {
            let mut left = Left::alone(Some(lock), screens);
            left.held(59);
            assert_eq!(left.was_due(59), None);
            assert_eq!(left.was_due(60), Some((What::Lock, MINUTE)));
            left.held(290);
            assert_eq!(left.was_due(300), None, "the first of the two is told");
        }
        let mut left = Left::alone(Some(5), 0);
        left.held(200);
        assert_eq!(left.was_due(299), None);
        assert_eq!(left.was_due(300), Some((What::Lock, 5 * MINUTE)));
    }

    #[test]
    fn screens_alone_were_due_by_their_own_clock_which_begins_anew_with_a_console_that_comes_back()
    {
        let mut left = Left::alone(None, 1);
        let (back, _) = left.at(2 * MINUTE);
        left.in_use.screens_begin_anew(back);
        left.held(121);
        assert_eq!(left.was_due(121), None);
        left.held(179);
        assert_eq!(left.was_due(179), None);
        assert_eq!(left.was_due(180), Some((What::Screens, MINUTE)));
        let mut left = Left::alone(None, 0);
        left.held(30);
        assert_eq!(left.was_due(36_000), None, "they never go off");
    }

    #[test]
    fn screens_that_are_not_lit_or_not_bachs_were_not_due() {
        let mut left = Left::alone(None, 1);
        left.held(59);
        let at = left.at(MINUTE);
        let dark = left.in_use.was_due(None, false, &BTreeSet::new(), at);
        assert_eq!(dark, None);
        assert_eq!(left.was_due(61), Some((What::Screens, MINUTE)));
    }

    #[test]
    fn a_lock_brings_the_end_of_the_light_nearer_and_never_puts_it_off() {
        let start = Instant::now();
        let ended = |lock_after: Duration| {
            let mut idle = Idle::new(waits(Some(5)), start);
            (0..=600)
                .map(Duration::from_secs)
                .find(|passed| {
                    idle.locked(*passed >= lock_after, start + *passed);
                    idle.due(start + *passed)
                })
                .unwrap()
        };
        assert_eq!(ended(MINUTE), 2 * MINUTE);
        assert_eq!(ended(4 * MINUTE), 5 * MINUTE);
        assert_eq!(ended(5 * MINUTE - Duration::from_secs(1)), 5 * MINUTE);
        assert_eq!(ended(5 * MINUTE), 5 * MINUTE);
        assert_eq!(ended(9 * MINUTE), 5 * MINUTE);
    }

    #[test]
    fn at_a_lock_each_use_lights_the_screens_for_a_minute_and_the_opening_counts_as_use() {
        let start = Instant::now();
        let mut idle = Idle::new(waits(None), start);
        idle.locked(true, start);
        assert!(!idle.due(start + MINUTE / 2));
        idle.active(start + MINUTE / 2);
        assert!(!idle.due(start + MINUTE));
        assert!(idle.due(start + MINUTE / 2 + MINUTE));
        assert!(!idle.due(start + 9 * MINUTE));
        idle.locked(false, start + 9 * MINUTE);
        assert!(!idle.due(start + 18 * MINUTE));
        assert!(idle.due(start + 19 * MINUTE));
    }

    #[test]
    fn screens_that_never_go_off_stay_on_at_a_lock_too() {
        let start = Instant::now();
        let mut idle = Idle::new(waits(Some(0)), start);
        idle.locked(true, start);
        assert!(!idle.due(start + 10_000 * MINUTE));
    }

    #[test]
    fn never_means_never_and_a_new_setting_starts_the_clock_again() {
        let start = Instant::now();
        let mut idle = Idle::new(waits(Some(0)), start);
        assert!(!idle.due(start + 10_000 * MINUTE));
        idle.wait(waits(Some(1)), start + 10_000 * MINUTE);
        assert!(!idle.due(start + 10_000 * MINUTE + MINUTE / 2));
        assert!(idle.due(start + 10_001 * MINUTE));
        idle.wait(waits(Some(1)), start + 10_002 * MINUTE);
        assert!(!idle.due(start + 10_002 * MINUTE));
        idle.wait(waits(Some(5)), start + 10_002 * MINUTE);
        assert!(!idle.due(start + 10_006 * MINUTE));
        assert!(idle.due(start + 10_007 * MINUTE));
    }

    #[test]
    fn on_battery_the_screens_go_off_by_the_time_for_the_battery() {
        let both = |usual, on_battery| {
            Waits::of(&Settings {
                screens_off_after_minutes: Some(usual),
                screens_off_on_battery_after_minutes: on_battery,
                ..Settings::default()
            })
        };
        assert_eq!(both(7, None), waits(Some(7)));
        let start = Instant::now();
        let ends = |waits: Waits, on_battery: fn(u64) -> bool| {
            let mut in_use: InUse<()> = InUse::new(waits, (start, None));
            let mut asked = Vec::new();
            let dark = (0..1_200).find(|passed| {
                let now = start + Duration::from_secs(*passed);
                if in_use.asks_for_the_supply(now) {
                    asked.push(*passed);
                    in_use.is_on_battery(on_battery(*passed));
                }
                in_use.screens_are_due(now)
            });
            (dark, asked)
        };
        assert_eq!(ends(both(5, Some(2)), |_| true), (Some(120), vec![80]));
        let asked = vec![80, 140, 200, 260];
        assert_eq!(ends(both(5, Some(2)), |_| false), (Some(300), asked));
        let pulled_out = ends(both(5, Some(2)), |at| at > 80);
        assert_eq!(pulled_out, (Some(140), vec![80, 140]));
        assert_eq!(ends(both(0, Some(2)), |_| true).0, Some(120));
        assert_eq!(ends(both(0, Some(2)), |_| false).0, None);
        assert_eq!(ends(both(5, Some(0)), |_| true).0, None);
        assert_eq!(ends(both(5, Some(5)), |_| true), (Some(300), Vec::new()));
        assert_eq!(ends(both(5, None), |_| true), (Some(300), Vec::new()));
    }

    #[test]
    fn who_uses_the_computer_is_asked_nothing_until_it_is_unused_again() {
        let start = Instant::now();
        let mut idle = Idle::new(waits(Some(5)), start);
        idle.waits.on_battery = after(Some(1));
        let at = |seconds| start + Duration::from_secs(seconds);
        assert!(!idle.asks_for_the_supply(at(19)));
        assert!(idle.asks_for_the_supply(at(20)));
        idle.active(at(21));
        assert!(!idle.asks_for_the_supply(at(40)));
        assert!(idle.asks_for_the_supply(at(41)));
        assert!(!idle.asks_for_the_supply(at(42)));
    }

    #[test]
    fn the_picture_gets_darker_half_a_minute_before_the_screens_go_off() {
        let start = Instant::now();
        let mut in_use: InUse<()> = InUse::new(waits(Some(2)), (start, None));
        let at = |ms: u64| (start + Duration::from_millis(ms), None);
        let dimness = |in_use: &InUse<()>, ms| in_use.dimness(None, true, at(ms));
        let seen = [89_000, 90_000, 90_500, 91_000, 119_000].map(|ms| dimness(&in_use, ms));
        assert_eq!(seen, [0, 0, 64, 128, 128]);
        in_use.touched((Touch::Key, ()), at(100_000));
        assert_eq!(dimness(&in_use, 100_001), 0);
        in_use.held_on(at(180_000));
        assert_eq!(dimness(&in_use, 215_000), 0, "a film plays");
        in_use.locked(true, true, at(220_000));
        assert_eq!(dimness(&in_use, 249_000), 0);
        assert_eq!(dimness(&in_use, 251_000), 128, "at a lock too");
        let never: InUse<()> = InUse::new(waits(Some(0)), (start, None));
        assert_eq!(dimness(&never, 90_000_000), 0);
    }

    #[test]
    fn the_picture_gets_darker_before_a_lock_that_comes_by_itself_too() {
        let start = Instant::now();
        let mut in_use: InUse<()> = InUse::new(waits(Some(10)), (start, None));
        let at = |seconds: u64| (start + Duration::from_secs(seconds), None);
        let lock = Some(5 * MINUTE);
        assert_eq!(in_use.dimness(lock, true, at(269)), 0);
        assert_eq!(in_use.dimness(lock, true, at(271)), 128);
        assert_eq!(in_use.dimness(None, true, at(271)), 0, "it never locks");
        in_use.held_on(at(270));
        assert_eq!(in_use.dimness(lock, true, at(271)), 0, "a film plays");
        assert_eq!(
            in_use.dimness(lock, false, at(271)),
            128,
            "and does not count"
        );
    }

    #[test]
    fn the_template_of_the_settings_file_says_when_the_screens_go_off() {
        let shown = crate::settings::template().screens_off_after_minutes;
        assert_eq!(shown, Some(MINUTES));
    }
}

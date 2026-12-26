use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use crate::control::{Holder, Overdue, Touch, What};

pub const MINUTES: u64 = 10;
const DARK_WHILE_LOCKED: Duration = Duration::from_secs(60);
const APART: Duration = Duration::from_millis(500);

pub fn after(minutes: Option<u64>) -> Option<Duration> {
    match minutes.unwrap_or(MINUTES) {
        0 => None,
        minutes => Some(Duration::from_secs(minutes.saturating_mul(60))),
    }
}

struct Idle {
    after: Option<Duration>,
    since: Instant,
    unheld: Instant,
    locked: Option<Instant>,
    off: bool,
}

impl Idle {
    fn new(after: Option<Duration>, now: Instant) -> Idle {
        Idle {
            after,
            since: now,
            unheld: now,
            locked: None,
            off: false,
        }
    }

    fn waits(&self) -> Option<Duration> {
        self.after
    }

    fn wait(&mut self, after: Option<Duration>, now: Instant) {
        if after != self.after {
            self.after = after;
            self.active(now);
        }
    }

    fn active(&mut self, now: Instant) {
        self.unheld = now;
        self.held(now);
    }

    fn held(&mut self, now: Instant) {
        self.since = now;
        self.off = false;
    }

    fn held_past(&self, now: Instant) -> Option<Duration> {
        let long = |since: Instant| now.saturating_duration_since(since);
        (self.after).filter(|after| long(self.unheld) >= *after && long(self.since) < *after)
    }

    fn locked(&mut self, locked: bool, now: Instant) {
        if locked {
            self.locked.get_or_insert(now);
        } else if self.locked.take().is_some() {
            self.active(now);
        }
    }

    fn due(&mut self, now: Instant) -> bool {
        let unused = self.after.and_then(|after| self.since.checked_add(after));
        let locked = self
            .locked
            .and_then(|locked| locked.max(self.since).checked_add(DARK_WHILE_LOCKED));
        let at = unused.map(|at| locked.map_or(at, |locked| locked.min(at)));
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
    pub fn new(screens_off_after: Option<Duration>, (now, boot): Moment) -> Self {
        Self {
            screens: Idle::new(screens_off_after, now),
            unused: Unused::new(now, boot),
            unheld: Unheld::new(now, boot),
            touched: (Unused::new(now, boot), None),
            overdue: None,
        }
    }

    pub fn screens_go_off_after(&self) -> Option<Duration> {
        self.screens.waits()
    }

    pub fn screens_wait(&mut self, after: Option<Duration>, now: Instant) {
        self.screens.wait(after, now);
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
        let mut idle = Idle::new(after(Some(2)), start);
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
        let mut in_use: InUse<&str> = InUse::new(None, (start, Some(boot)));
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
                in_use: InUse::new(after(Some(screens)), (start, Some(BOOT))),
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
            let mut idle = Idle::new(after(Some(5)), start);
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
        let mut idle = Idle::new(after(None), start);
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
        let mut idle = Idle::new(None, start);
        idle.locked(true, start);
        assert!(!idle.due(start + 10_000 * MINUTE));
    }

    #[test]
    fn never_means_never_and_a_new_setting_starts_the_clock_again() {
        let start = Instant::now();
        let mut idle = Idle::new(None, start);
        assert!(!idle.due(start + 10_000 * MINUTE));
        idle.wait(after(Some(1)), start + 10_000 * MINUTE);
        assert!(!idle.due(start + 10_000 * MINUTE + MINUTE / 2));
        assert!(idle.due(start + 10_001 * MINUTE));
        idle.wait(after(Some(1)), start + 10_002 * MINUTE);
        assert!(!idle.due(start + 10_002 * MINUTE));
        idle.wait(after(Some(5)), start + 10_002 * MINUTE);
        assert!(!idle.due(start + 10_006 * MINUTE));
        assert!(idle.due(start + 10_007 * MINUTE));
    }

    #[test]
    fn the_template_of_the_settings_file_says_when_the_screens_go_off() {
        let shown = crate::settings::template().screens_off_after_minutes;
        assert_eq!(shown, Some(MINUTES));
    }
}

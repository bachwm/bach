use std::time::{Duration, Instant};

use crate::adapter::Clocks;

const SHOWS_WITHIN: Duration = Duration::from_secs(1);
const DARK_WITHIN: Duration = Duration::from_millis(4_500);
const TRIES_EVERY: Duration = Duration::from_millis(250);
const GIVEN_AWAY_FOR_A_SLEEP: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct GivenAway(Option<Instant>);

impl GivenAway {
    pub fn happens(&mut self, showed_the_session: bool, now: Instant) {
        self.0 = showed_the_session.then_some(now);
    }

    pub fn was_for_a_sleep(&mut self, found_one: bool, clocks: Clocks, now: Instant) -> bool {
        if !found_one && clocks == Clocks::Steady {
            let recent = |at: &Instant| now.saturating_duration_since(*at) < GIVEN_AWAY_FOR_A_SLEEP;
            self.0 = self.0.filter(recent);
        }
        found_one && self.0.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    WaitUntil(Instant),
    SwitchOff,
    SwitchOffAndStay,
    TryAgain,
    LetGo { bared: bool },
}

pub struct Falling {
    since: Instant,
    tried: Option<Instant>,
}

pub fn hears_a_notice<L>(
    falls: &mut Option<Falling>,
    holds: &mut Option<L>,
    lock: Option<L>,
    now: Instant,
) {
    if falls.is_none() || lock.is_some() {
        *holds = lock;
    }
    falls.get_or_insert_with(|| Falling::new(now));
}

impl Falling {
    pub fn new(now: Instant) -> Falling {
        Falling {
            since: now,
            tried: None,
        }
    }

    pub fn next(&mut self, dark: bool, waits_for_the_lock: bool, now: Instant) -> Step {
        let shows_until = self.since + SHOWS_WITHIN;
        let dark_until = self.since + DARK_WITHIN;
        match self.tried {
            None if !waits_for_the_lock => Step::SwitchOff,
            None if now < shows_until => Step::WaitUntil(shows_until),
            None => {
                self.tried = Some(now);
                Step::SwitchOffAndStay
            }
            Some(_) if dark || !waits_for_the_lock => Step::LetGo { bared: false },
            Some(_) if now >= dark_until => Step::LetGo { bared: true },
            Some(tried) if now >= tried + TRIES_EVERY => {
                self.tried = Some(now);
                Step::TryAgain
            }
            Some(tried) => Step::WaitUntil((tried + TRIES_EVERY).min(dark_until)),
        }
    }

    pub fn overtaken(&self, dark: bool, waits_for_the_lock: bool) -> bool {
        !dark && waits_for_the_lock
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(since: Instant, ms: u64) -> Instant {
        since + Duration::from_millis(ms)
    }

    #[test]
    fn a_second_notice_keeps_logind_waiting_and_starts_no_new_time() {
        let since = Instant::now();
        let mut falls = None;
        let mut holds = None;
        hears_a_notice(&mut falls, &mut holds, Some("first"), since);
        assert_eq!(holds, Some("first"));
        hears_a_notice(&mut falls, &mut holds, None, after(since, 900));
        assert_eq!(holds, Some("first"));
        let falling = falls.as_mut().unwrap();
        assert_eq!(
            falling.next(false, true, after(since, 900)),
            Step::WaitUntil(after(since, 1_000))
        );
        assert_eq!(
            falling.next(false, true, after(since, 1_000)),
            Step::SwitchOffAndStay
        );
        hears_a_notice(&mut falls, &mut holds, None, after(since, 4_400));
        assert_eq!(holds, Some("first"));
        assert_eq!(
            falls
                .as_mut()
                .unwrap()
                .next(false, true, after(since, 4_500)),
            Step::LetGo { bared: true }
        );
        hears_a_notice(&mut falls, &mut holds, Some("second"), after(since, 4_600));
        assert_eq!(holds, Some("second"));
        falls = None;
        hears_a_notice(&mut falls, &mut holds, None, after(since, 5_000));
        assert_eq!(holds, None);
    }

    #[test]
    fn a_display_given_away_a_moment_before_a_sleep_was_given_away_for_it() {
        let since = Instant::now();
        let mut given_away = GivenAway::default();
        assert!(!given_away.was_for_a_sleep(true, Clocks::Jumped, since));
        given_away.happens(false, since);
        assert!(!given_away.was_for_a_sleep(true, Clocks::Jumped, since));
        for (awake, for_it) in [(0, true), (1_999, true), (2_000, false), (60_000, false)] {
            given_away.happens(true, since);
            assert!(!given_away.was_for_a_sleep(false, Clocks::Steady, after(since, awake)));
            let looked = after(since, awake + 1);
            let found = given_away.was_for_a_sleep(true, Clocks::Jumped, looked);
            assert_eq!(found, for_it, "{awake}");
        }
    }

    #[test]
    fn the_time_in_which_bach_stands_still_after_a_sleep_is_no_time_before_it() {
        let since = Instant::now();
        let mut given_away = GivenAway::default();
        given_away.happens(true, since);
        assert!(given_away.was_for_a_sleep(true, Clocks::Jumped, after(since, 2_460)));
        given_away.happens(true, since);
        assert!(!given_away.was_for_a_sleep(false, Clocks::Steady, after(since, 900)));
        assert!(given_away.was_for_a_sleep(true, Clocks::Jumped, after(since, 60_000)));
    }

    #[test]
    fn clocks_that_cannot_be_read_do_not_say_that_the_machine_stayed_awake() {
        let since = Instant::now();
        let mut given_away = GivenAway::default();
        for found_by in [Clocks::Jumped, Clocks::Steady, Clocks::Unread] {
            given_away.happens(true, since);
            for unread in [2_460, 60_000] {
                let looked = after(since, unread);
                assert!(!given_away.was_for_a_sleep(false, Clocks::Unread, looked));
            }
            let looked = after(since, 60_001);
            assert!(given_away.was_for_a_sleep(true, found_by, looked));
        }
        assert!(!given_away.was_for_a_sleep(false, Clocks::Steady, after(since, 60_002)));
        assert!(!given_away.was_for_a_sleep(true, Clocks::Jumped, after(since, 60_003)));
    }

    #[test]
    fn the_screens_go_off_at_once_when_nothing_has_to_be_shown_first() {
        let since = Instant::now();
        let open_or_shown = Falling::new(since).next(false, false, since);
        assert_eq!(open_or_shown, Step::SwitchOff);
        let mut shown_later = Falling::new(since);
        assert_eq!(
            shown_later.next(false, true, since),
            Step::WaitUntil(after(since, 1_000))
        );
        assert_eq!(
            shown_later.next(false, false, after(since, 40)),
            Step::SwitchOff
        );
    }

    #[test]
    fn a_lock_that_is_not_shown_holds_the_sleep_for_a_second_and_then_the_screens_go_off() {
        let since = Instant::now();
        let mut falls = Falling::new(since);
        let waits = Step::WaitUntil(after(since, 1_000));
        assert_eq!(falls.next(false, true, since), waits);
        assert_eq!(falls.next(false, true, after(since, 999)), waits);
        let at = after(since, 1_000);
        assert_eq!(falls.next(false, true, at), Step::SwitchOffAndStay);
        assert_eq!(falls.next(true, true, at), Step::LetGo { bared: false });
    }

    #[test]
    fn screens_that_stay_lit_are_tried_again_until_shortly_before_logind_goes_on_by_itself() {
        let since = Instant::now();
        let mut falls = Falling::new(since);
        let mut now = after(since, 1_000);
        assert_eq!(falls.next(false, true, now), Step::SwitchOffAndStay);
        let mut tries = 0;
        let last = loop {
            match falls.next(false, true, now) {
                Step::WaitUntil(at) => {
                    assert!(at > now);
                    now = at;
                }
                Step::TryAgain => tries += 1,
                step => break step,
            }
        };
        assert_eq!(last, Step::LetGo { bared: true });
        assert_eq!(now, after(since, 4_500));
        assert_eq!(tries, 13);
        assert!(DARK_WITHIN < Duration::from_secs(5));
    }

    #[test]
    fn a_machine_that_sleeps_before_the_tries_are_over_may_have_shown_the_session() {
        let since = Instant::now();
        let mut falls = Falling::new(since);
        assert!(falls.overtaken(false, true));
        assert!(!falls.overtaken(false, false));
        let at = after(since, 1_000);
        assert_eq!(falls.next(false, true, at), Step::SwitchOffAndStay);
        assert_eq!(
            falls.next(false, true, at),
            Step::WaitUntil(after(since, 1_250))
        );
        assert!(falls.overtaken(false, true));
        assert_eq!(falls.next(false, true, after(since, 1_250)), Step::TryAgain);
        assert!(!falls.overtaken(true, true));
    }

    #[test]
    fn screens_that_go_off_at_a_later_try_let_the_sleep_go_on_with_nothing_bared() {
        let since = Instant::now();
        let mut falls = Falling::new(since);
        let at = after(since, 1_000);
        assert_eq!(falls.next(false, true, at), Step::SwitchOffAndStay);
        let again = after(since, 1_250);
        assert_eq!(falls.next(false, true, at), Step::WaitUntil(again));
        assert_eq!(falls.next(false, true, again), Step::TryAgain);
        assert_eq!(falls.next(true, true, again), Step::LetGo { bared: false });
    }
}

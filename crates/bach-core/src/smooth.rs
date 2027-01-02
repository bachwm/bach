use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub use bach_status::{Frames, Loaded, Refreshes, SLOW, Smoothness};

use crate::flip::Pacer;
use crate::watchdog::{Doing, Slow};

pub const TOLD_EVERY: Duration = Duration::from_secs(60);
const PAUSE: u32 = 240;
const PLACES: usize = 32;
const NOT_COUNTED: u32 = 0;
const NANOS_IN_A_THOUSAND_SECONDS: u128 = 1_000_000_000_000;

#[derive(Clone, Copy, Debug, Default)]
pub struct Shown {
    last: Option<u32>,
    shown_at: Option<Duration>,
    woke: Option<Duration>,
    pub ever: Refreshes,
    pub frames: Frames,
}

impl Shown {
    pub fn wakes(&mut self, at: Duration) {
        self.woke = Some(at);
    }

    pub fn completed(
        &mut self,
        pacer: &mut Pacer,
        sequence: Option<u32>,
        (at, refresh_mhz): (Duration, i32),
    ) -> Option<Refreshes> {
        let switches = pacer.frame_switches();
        if !pacer.completed() {
            return None;
        }
        let woke = self.woke.take();
        let before = self.shown_at.replace(at);
        if switches || woke.is_some() {
            self.last = None;
        }
        let since = match sequence.filter(|sequence| *sequence != NOT_COUNTED) {
            Some(sequence) => self.frame(sequence),
            None if switches || woke.is_some() => Refreshes::default(),
            None => {
                self.last = None;
                let took = at.saturating_sub(before.unwrap_or(at));
                self.counted(nearest_refreshes(took, refresh_mhz))
            }
        };
        Some(match woke.filter(|_| !switches) {
            Some(woke) => self.counted(refreshes_in(at.saturating_sub(woke), refresh_mhz)),
            None => since,
        })
    }

    fn frame(&mut self, sequence: u32) -> Refreshes {
        let last = self.last.replace(sequence);
        self.counted(last.map_or(0, |last| sequence.wrapping_sub(last)))
    }

    fn counted(&mut self, passed: u32) -> Refreshes {
        if !(1..=PAUSE).contains(&passed) {
            return Refreshes::default();
        }
        let more = Refreshes {
            all: u64::from(passed),
            missed: u64::from(passed - 1),
        };
        self.ever.add(more);
        more
    }
}

fn nearest_refreshes(took: Duration, refresh_mhz: i32) -> u32 {
    let rate = u128::try_from(refresh_mhz).unwrap_or(0);
    let refreshes = took.as_nanos().saturating_mul(rate) + NANOS_IN_A_THOUSAND_SECONDS / 2;
    u32::try_from(refreshes / NANOS_IN_A_THOUSAND_SECONDS).unwrap_or(u32::MAX)
}

fn refreshes_in(took: Duration, refresh_mhz: i32) -> u32 {
    let Some(rate) = u128::try_from(refresh_mhz).ok().filter(|rate| *rate > 0) else {
        return 0;
    };
    let refreshes = took.as_nanos().saturating_mul(rate);
    let begun = refreshes.div_ceil(NANOS_IN_A_THOUSAND_SECONDS);
    u32::try_from(begun.max(1)).unwrap_or(u32::MAX)
}

#[derive(Debug)]
pub struct Lately {
    since: Instant,
    screens: BTreeMap<Option<u64>, Refreshes>,
    loaded: Loaded,
}

impl Lately {
    pub fn since(now: Instant) -> Lately {
        Lately {
            since: now,
            screens: BTreeMap::new(),
            loaded: Loaded::default(),
        }
    }

    pub fn refreshed(&mut self, place: Option<u64>, more: Refreshes) {
        let has_room = self.screens.len() < PLACES || self.screens.contains_key(&place);
        let place = place.filter(|_| has_room);
        self.screens.entry(place).or_default().add(more);
    }

    pub fn loaded(&mut self, more: Loaded) {
        self.loaded.add(more);
    }

    pub fn due(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) >= TOLD_EVERY
    }

    pub fn told(&mut self, now: Instant, slow: Vec<(Doing, Slow)>) -> Option<String> {
        let done = std::mem::replace(self, Lately::since(now));
        let all = Smoothness {
            screens: done.screens.into_iter().collect(),
            frames: Vec::new(),
            slow,
            loaded: done.loaded,
        };
        all.over(now.saturating_duration_since(done.since))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flip::Tick;
    use crate::watchdog::Pulse;

    fn refreshes(all: u64, missed: u64) -> Refreshes {
        Refreshes { all, missed }
    }

    #[test]
    fn a_screen_that_shows_a_new_picture_at_each_refresh_misses_none() {
        let mut shown = Shown::default();
        for sequence in 7..67 {
            shown.frame(sequence);
        }
        assert_eq!(shown.ever, refreshes(59, 0));
    }

    #[test]
    fn each_refresh_that_passes_without_a_new_picture_is_counted() {
        let mut shown = Shown::default();
        let told = [10, 11, 13, 14, 18].map(|sequence| shown.frame(sequence));
        let (none, one) = (refreshes(0, 0), refreshes(1, 0));
        assert_eq!(told, [none, one, refreshes(2, 1), one, refreshes(4, 3)]);
        assert_eq!(shown.ever, refreshes(8, 4));
    }

    #[test]
    fn a_pause_a_counter_that_starts_anew_and_one_that_stands_still_count_for_nothing() {
        let mut shown = Shown::default();
        for sequence in [10, 10 + PAUSE + 1, 5, 5] {
            shown.frame(sequence);
        }
        assert_eq!(shown.ever, refreshes(0, 0));
        shown.frame(6);
        assert_eq!(shown.ever, refreshes(1, 0));
        let mut shown = Shown::default();
        shown.frame(u32::MAX);
        shown.frame(1);
        assert_eq!(shown.ever, refreshes(2, 1));
    }

    #[test]
    fn a_new_mode_that_is_shown_late_is_no_missed_refresh() {
        let mut shown = Shown::default();
        let begun = Instant::now();
        let now = Duration::ZERO;
        let mut pacer = Pacer::default();
        assert_eq!(shown.completed(&mut pacer, Some(99), (now, 60_000)), None);
        pacer.submitted(begun);
        let none = Some(refreshes(0, 0));
        assert_eq!(shown.completed(&mut pacer, Some(100), (now, 60_000)), none);
        pacer.submitted(begun);
        let three = Some(refreshes(3, 2));
        assert_eq!(shown.completed(&mut pacer, Some(103), (now, 60_000)), three);
        pacer.switched(begun);
        let much_later = begun + Duration::from_secs(60);
        assert_eq!(pacer.tick(true, much_later), Tick::Stall);
        pacer.wait_again(much_later);
        assert_eq!(shown.completed(&mut pacer, Some(150), (now, 60_000)), none);
        pacer.submitted(much_later);
        let two = Some(refreshes(2, 1));
        assert_eq!(shown.completed(&mut pacer, Some(152), (now, 60_000)), two);
        pacer.submitted(much_later);
        assert_eq!(shown.completed(&mut pacer, None, (now, 60_000)), none);
        assert_eq!(shown.ever, refreshes(5, 3));
    }

    struct Desk {
        shown: Shown,
        pacer: Pacer,
        begun: Instant,
    }

    impl Desk {
        fn new() -> Desk {
            Desk {
                shown: Shown::default(),
                pacer: Pacer::default(),
                begun: Instant::now(),
            }
        }

        fn wakes(&mut self, sequence: Option<u32>, took: Duration) -> Refreshes {
            let woke = Duration::from_secs(983);
            self.shown.wakes(woke);
            self.frame(sequence, woke + took)
        }

        fn frame(&mut self, sequence: Option<u32>, at: Duration) -> Refreshes {
            self.pacer.submitted(self.begun);
            let clock = (at, 60_000);
            let more = self.shown.completed(&mut self.pacer, sequence, clock);
            more.unwrap()
        }
    }

    #[test]
    fn the_time_a_screen_rested_is_no_missed_refresh_but_a_late_first_frame_is() {
        let ms = Duration::from_millis;
        let mut desk = Desk::new();
        assert_eq!(desk.frame(Some(100), ms(16)), refreshes(0, 0));
        assert_eq!(desk.frame(Some(101), ms(33)), refreshes(1, 0));
        assert_eq!(desk.wakes(Some(160), ms(2)), refreshes(1, 0));
        assert_eq!(desk.frame(Some(161), ms(0)), refreshes(1, 0));
        assert_eq!(desk.wakes(Some(200), ms(20)), refreshes(2, 1));
        assert_eq!(desk.wakes(Some(240), ms(50)), refreshes(3, 2));
        assert_eq!(desk.frame(Some(242), ms(0)), refreshes(2, 1));
        assert_eq!(desk.shown.ever, refreshes(10, 4));
    }

    #[test]
    fn a_first_frame_is_late_as_soon_as_one_refresh_has_passed() {
        for (nanos, missed) in [
            (0, 0),
            (16_666_666, 0),
            (16_666_667, 1),
            (33_333_333, 1),
            (33_333_334, 2),
        ] {
            let more = Desk::new().wakes(Some(7), Duration::from_nanos(nanos));
            assert_eq!(more, refreshes(missed + 1, missed), "{nanos}");
        }
        assert_eq!(refreshes_in(Duration::from_nanos(50_000_000), 60_000), 3);
        assert_eq!(refreshes_in(Duration::from_secs(1), 0), 0);
    }

    #[test]
    fn a_first_frame_that_has_no_number_lets_the_count_begin_anew() {
        let ms = Duration::from_millis;
        let mut desk = Desk::new();
        assert_eq!(desk.frame(Some(100), ms(0)), refreshes(0, 0));
        assert_eq!(desk.wakes(None, ms(5)), refreshes(1, 0));
        assert_eq!(desk.frame(Some(162), ms(0)), refreshes(0, 0));
        assert_eq!(desk.frame(Some(163), ms(0)), refreshes(1, 0));
    }

    #[test]
    fn a_card_that_does_not_number_its_refreshes_is_counted_by_the_clock() {
        let ms = Duration::from_millis;
        for sequence in [Some(NOT_COUNTED), None] {
            let mut desk = Desk::new();
            let told = [1_000, 1_017, 1_032, 1_066, 9_000].map(|at| desk.frame(sequence, ms(at)));
            let (none, one) = (refreshes(0, 0), refreshes(1, 0));
            assert_eq!(told, [none, one, one, refreshes(2, 1), none]);
            assert_eq!(desk.wakes(sequence, ms(5)), one);
        }
    }

    #[test]
    fn a_refresh_counted_by_the_clock_is_not_counted_again_by_the_next_number() {
        let ms = Duration::from_millis;
        for (first, again) in [(100, 102), (u32::MAX, 1)] {
            let mut desk = Desk::new();
            desk.frame(Some(first), ms(1_000));
            desk.frame(Some(NOT_COUNTED), ms(1_017));
            desk.frame(Some(again), ms(1_033));
            assert_eq!(desk.shown.ever, refreshes(1, 0));
            assert_eq!(desk.frame(Some(again + 1), ms(1_050)), refreshes(1, 0));
        }
    }

    fn minute() -> (Instant, Lately) {
        let begun = Instant::now();
        (begun, Lately::since(begun))
    }

    #[test]
    fn a_smooth_minute_is_not_told_and_another_is_told_in_one_line() {
        let (begun, mut lately) = minute();
        lately.refreshed(Some(2), refreshes(3_600, 0));
        lately.loaded(Loaded {
            pictures: 30,
            bytes: 90_000_000,
        });
        assert!(!lately.due(begun + TOLD_EVERY - Duration::from_millis(1)));
        assert!(lately.due(begun + TOLD_EVERY));
        assert_eq!(lately.told(begun + TOLD_EVERY, Vec::new()), None);
        lately.refreshed(Some(2), refreshes(1_000, 7));
        lately.refreshed(Some(2), refreshes(200, 0));
        lately.loaded(Loaded {
            pictures: 1,
            bytes: 4_000_000,
        });
        let after = begun + TOLD_EVERY + Duration::from_millis(1_008);
        assert_eq!(
            lately.told(after, Vec::new()).as_deref(),
            Some(
                "in 1.0 s: place 2: 7 of 1200 refreshes without a new picture; work of 8 ms or longer: none; app pictures loaded for drawing: 1, 4 MB"
            )
        );
        assert_eq!(lately.told(after, Vec::new()), None);
    }

    #[test]
    fn what_a_screen_missed_before_it_went_is_still_told() {
        let (begun, mut lately) = minute();
        let mut gone = Shown::default();
        for sequence in [100, 112] {
            lately.refreshed(Some(2), gone.frame(sequence));
        }
        let mut lit_again = Shown::default();
        for sequence in [400, 401, 402] {
            lately.refreshed(Some(2), lit_again.frame(sequence));
        }
        assert_eq!(lit_again.ever, refreshes(2, 0));
        let told = lately
            .told(begun + TOLD_EVERY + Duration::from_millis(8), Vec::new())
            .unwrap();
        assert!(
            told.starts_with("in 60.0 s: place 2: 11 of 14 refreshes without a new picture; "),
            "{told}"
        );
    }

    #[test]
    fn long_work_is_told_with_the_minute_it_fell_into() {
        let (begun, mut lately) = minute();
        let pulse = Pulse::default();
        let long = Duration::from_millis(21);
        pulse.spent(Doing::Loading, long);
        let mut told = |minutes: u32| {
            let now = begun + TOLD_EVERY * minutes;
            assert!(lately.due(now));
            lately.told(now, pulse.takes_slow_lately())
        };
        let loading = told(1).unwrap();
        assert!(loading.contains("while loading what apps drew 1 times, 21 ms at the longest"));
        assert_eq!(told(2), None);
        pulse.spent(Doing::Seat, long);
        let seat = told(3).unwrap();
        assert!(seat.contains("work of 8 ms or longer: while asking the seat 1 times"));
    }

    #[test]
    fn more_places_than_there_can_be_screens_are_told_together() {
        let (begun, mut lately) = minute();
        for place in 1..=1_000 {
            lately.refreshed(Some(place), refreshes(2, 1));
        }
        assert_eq!(lately.screens.len(), PLACES + 1);
        let told = lately.told(begun + TOLD_EVERY, Vec::new()).unwrap();
        assert!(told.contains("a screen with no place: 968 of 1936 refreshes"));
    }
}

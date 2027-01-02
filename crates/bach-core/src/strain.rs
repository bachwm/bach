use std::time::{Duration, Instant};

use bach_config::UnderLoad;
use bach_status::{CARD_IS_LATE, LeftOut};

const FEWEST: u32 = 3;
const HALF_THE_FIRST_REST: u32 = 5;
const LONGEST_REST: u32 = 320;
const TRUSTED_WINDOWS: u32 = 60;

pub fn said(left_out: Option<LeftOut>) -> String {
    match left_out {
        None => "the graphics card keeps up again; every effect is drawn".to_string(),
        Some(left_out) => format!("{CARD_IS_LATE}; {} are left out", left_out.said()),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Begun {
    at: Instant,
    pub looks: bool,
    pub animations: bool,
}

impl Begun {
    pub fn at(at: Instant) -> Begun {
        Begun {
            at,
            looks: false,
            animations: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Counted {
    since: Instant,
    frames: u32,
    late: u32,
    effects: bool,
}

impl Counted {
    fn since(since: Instant) -> Counted {
        Counted {
            since,
            frames: 0,
            late: 0,
            effects: false,
        }
    }
}

#[derive(Debug)]
pub struct Strain {
    under_load: UnderLoad,
    effects: bool,
    counted: Option<Counted>,
    heavy: bool,
    calm: u32,
    rest: u32,
}

impl Strain {
    pub fn new(under_load: UnderLoad) -> Strain {
        Strain {
            under_load,
            effects: true,
            counted: None,
            heavy: false,
            calm: 0,
            rest: HALF_THE_FIRST_REST,
        }
    }

    pub fn starts_over(&mut self) {
        *self = Strain::new(self.under_load);
    }

    pub fn keeps(&mut self, under_load: UnderLoad) {
        if under_load != self.under_load {
            *self = Strain::new(under_load);
        }
    }

    pub fn left_out(&self) -> Option<LeftOut> {
        match self.under_load {
            _ if self.effects => None,
            UnderLoad::KeepAll => None,
            UnderLoad::KeepAnimations => Some(LeftOut::Looks),
            UnderLoad::DropEffects => Some(LeftOut::LooksAndAnimations),
        }
    }

    pub fn looks(&self) -> bool {
        self.left_out().is_none()
    }

    pub fn animations(&self) -> bool {
        self.left_out() != Some(LeftOut::LooksAndAnimations)
    }

    fn could_leave_out(&self, begun: Begun) -> bool {
        match self.under_load {
            UnderLoad::KeepAll => false,
            UnderLoad::KeepAnimations => begun.looks,
            UnderLoad::DropEffects => begun.looks || begun.animations,
        }
    }

    pub fn completed(&mut self, begun: Begun, refresh_mhz: i32, now: Instant) -> Option<bool> {
        let in_time = in_time(refresh_mhz)?;
        let took = now.saturating_duration_since(begun.at);
        let changed = self.passes(now);
        let mut counted = self.counted.unwrap_or_else(|| Counted::since(now));
        counted.frames = counted.frames.saturating_add(1);
        counted.late = counted.late.saturating_add(u32::from(took > in_time));
        counted.effects |= self.could_leave_out(begun);
        self.counted = Some(counted);
        changed
    }

    pub fn passes(&mut self, now: Instant) -> Option<bool> {
        let counted = self.counted?;
        let passed = now.saturating_duration_since(counted.since).as_secs();
        if passed == 0 {
            return None;
        }
        self.counted = Some(Counted::since(counted.since + Duration::from_secs(passed)));
        let changed = self.window(counted);
        if passed == 1 {
            return changed;
        }
        self.heavy = false;
        changed.or_else(|| self.rests_for(passed - 1))
    }

    fn window(&mut self, counted: Counted) -> Option<bool> {
        if counted.late >= FEWEST && counted.late.saturating_mul(10) >= counted.frames {
            self.calm = 0;
            let twice = std::mem::replace(&mut self.heavy, counted.effects);
            if !(self.effects && twice && counted.effects) {
                return None;
            }
            self.rest = self.rest.saturating_mul(2).min(LONGEST_REST);
            return self.turns(false);
        }
        self.heavy = false;
        if counted.frames < FEWEST && (self.effects || counted.late > 0) {
            return None;
        }
        self.calm = self
            .calm
            .saturating_add(u32::from(counted.effects || !self.effects));
        if self.effects && self.calm >= TRUSTED_WINDOWS {
            self.rest = HALF_THE_FIRST_REST;
        }
        if self.effects || self.calm < self.rest {
            return None;
        }
        self.turns(true)
    }

    fn rests_for(&mut self, seconds: u64) -> Option<bool> {
        if self.effects {
            return None;
        }
        let seconds = u32::try_from(seconds).unwrap_or(u32::MAX);
        self.calm = self.calm.saturating_add(seconds);
        if self.calm < self.rest {
            return None;
        }
        self.turns(true)
    }

    fn turns(&mut self, effects: bool) -> Option<bool> {
        self.effects = effects;
        self.heavy = false;
        self.calm = 0;
        Some(effects)
    }
}

fn in_time(refresh_mhz: i32) -> Option<Duration> {
    let rate = u64::try_from(refresh_mhz).ok().filter(|rate| *rate > 0)?;
    Some(Duration::from_nanos(1_500_000_000_000 / rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: i32 = 60_000;
    const PERIOD: Duration = Duration::from_micros(16_667);

    struct Screen {
        strain: Strain,
        now: Instant,
        turned: Vec<bool>,
    }

    fn screen() -> Screen {
        Screen {
            strain: Strain::new(UnderLoad::DropEffects),
            now: Instant::now(),
            turned: Vec::new(),
        }
    }

    impl Screen {
        fn took(&mut self, took: Duration, effects: bool) {
            let begun = Begun {
                at: self.now - took,
                looks: effects,
                animations: false,
            };
            let turned = self.strain.completed(begun, RATE, self.now);
            self.turned.extend(turned);
        }

        fn seconds(&mut self, seconds: u32, late: bool, effects: bool) {
            for _ in 0..seconds * 10 {
                self.took(PERIOD * if late { 2 } else { 1 }, effects);
                self.now += Duration::from_millis(100);
            }
        }

        fn drops(&mut self) {
            self.seconds(3, true, true);
            assert!(!self.strain.looks());
        }

        fn calm_until_back(&mut self) -> u32 {
            let mut calm = 0;
            while !self.strain.looks() {
                self.seconds(1, false, false);
                calm += 1;
            }
            calm
        }
    }

    #[test]
    fn a_card_that_keeps_missing_frames_draws_no_effects_until_it_keeps_up() {
        let mut screen = screen();
        screen.seconds(100, true, true);
        assert_eq!(screen.turned, [false]);
        screen.seconds(100, false, false);
        assert_eq!(screen.turned, [false, true]);
    }

    #[test]
    fn what_a_late_card_leaves_out_is_as_the_settings_say() {
        let looks = Some(LeftOut::Looks);
        let all = Some(LeftOut::LooksAndAnimations);
        for (under_load, (dressed, moving)) in [
            (UnderLoad::KeepAnimations, (looks, None)),
            (UnderLoad::DropEffects, (all, all)),
            (UnderLoad::KeepAll, (None, None)),
        ] {
            for (looks, animations, wanted) in [(true, false, dressed), (false, true, moving)] {
                let mut screen = screen();
                screen.strain.keeps(under_load);
                for _ in 0..30 {
                    let begun = Begun {
                        at: screen.now - PERIOD * 2,
                        looks,
                        animations,
                    };
                    screen.strain.completed(begun, RATE, screen.now);
                    screen.now += Duration::from_millis(100);
                }
                let strain = &screen.strain;
                assert_eq!(strain.left_out(), wanted, "{under_load:?}");
                assert_eq!(strain.looks(), wanted.is_none());
                assert_eq!(strain.animations(), wanted != all);
            }
        }
    }

    #[test]
    fn another_setting_brings_everything_back_and_the_same_one_does_not() {
        let mut screen = screen();
        screen.drops();
        screen.strain.keeps(UnderLoad::DropEffects);
        assert!(!screen.strain.looks());
        screen.strain.keeps(UnderLoad::KeepAnimations);
        assert!(screen.strain.looks());
        screen.drops();
        assert!(screen.strain.animations());
        screen.strain.starts_over();
        assert!(screen.strain.looks());
        screen.drops();
        assert_eq!(screen.strain.left_out(), Some(LeftOut::Looks));
    }

    #[test]
    fn a_hiccup_a_steady_card_and_late_frames_without_effects_change_nothing() {
        let mut screen = screen();
        screen.seconds(30, false, true);
        screen.seconds(1, true, true);
        screen.seconds(30, false, true);
        screen.seconds(30, true, false);
        for _ in 0..5 {
            screen.seconds(1, true, true);
            screen.seconds(1, true, false);
        }
        assert!(screen.turned.is_empty());
    }

    #[test]
    fn a_tenth_of_the_frames_late_is_too_much_and_less_is_not() {
        for (every, wanted) in [(10, false), (14, true)] {
            let mut screen = screen();
            for frame in 0..240 {
                let late = frame % every == 0;
                screen.took(PERIOD * if late { 2 } else { 1 }, true);
                screen.now += Duration::from_millis(25);
            }
            assert_eq!(screen.strain.looks(), wanted, "{every}");
        }
    }

    #[test]
    fn the_wait_for_the_effects_doubles_until_they_were_drawn_for_a_calm_minute() {
        let mut screen = screen();
        let waits: Vec<u32> = (0..8)
            .map(|_| {
                screen.drops();
                screen.calm_until_back()
            })
            .collect();
        for (wait, wanted) in waits.iter().zip([10, 20, 40, 80, 160, 320, 320, 320]) {
            assert!(wait.abs_diff(wanted) <= 1, "{waits:?}");
        }
        screen.seconds(100, false, false);
        screen.drops();
        assert!(screen.calm_until_back() > 300);
        screen.seconds(62, false, true);
        screen.drops();
        assert!(screen.calm_until_back() <= 11);
    }

    #[test]
    fn a_heavy_second_starts_the_calm_over_and_a_time_without_frames_is_calm() {
        let mut screen = screen();
        screen.drops();
        for _ in 0..20 {
            screen.seconds(7, false, false);
            screen.seconds(1, true, false);
        }
        assert_eq!(screen.turned, [false]);
        screen.now += Duration::from_secs(5);
        screen.took(PERIOD, false);
        assert_eq!(screen.turned, [false]);
        screen.now += Duration::from_secs(8);
        screen.took(PERIOD, false);
        assert_eq!(screen.turned, [false, true]);
    }

    #[test]
    fn the_effects_come_back_without_a_frame_and_no_part_of_a_second_is_lost() {
        let mut screen = screen();
        screen.drops();
        let mut waited = Duration::ZERO;
        while !screen.strain.looks() {
            screen.now += Duration::from_millis(2_500);
            waited += Duration::from_millis(2_500);
            screen.turned.extend(screen.strain.passes(screen.now));
        }
        assert_eq!(screen.turned, [false, true]);
        assert!(waited <= Duration::from_millis(12_500), "{waited:?}");
    }

    #[test]
    fn a_clock_that_ticks_on_an_idle_screen_brings_the_effects_back_and_a_late_one_does_not() {
        for (late, wanted) in [(false, true), (true, false)] {
            let mut screen = screen();
            screen.drops();
            for _ in 0..30 {
                screen.now += Duration::from_secs(1);
                screen.took(PERIOD * if late { 2 } else { 1 }, false);
            }
            assert_eq!(screen.strain.looks(), wanted);
        }
    }

    #[test]
    fn two_heavy_seconds_with_a_pause_between_them_change_nothing() {
        let mut screen = screen();
        for _ in 0..5 {
            screen.seconds(1, true, true);
            screen.now += Duration::from_secs(3);
        }
        assert!(screen.turned.is_empty());
    }

    #[test]
    fn a_frame_is_late_only_after_one_and_a_half_refreshes() {
        let cutoff = Duration::from_millis(25);
        for (took, wanted) in [(cutoff, true), (cutoff + Duration::from_nanos(1), false)] {
            let mut screen = screen();
            for _ in 0..30 {
                screen.took(took, true);
                screen.now += Duration::from_millis(100);
            }
            assert_eq!(screen.strain.looks(), wanted, "{took:?}");
        }
    }

    #[test]
    fn a_screen_without_a_rate_counts_nothing() {
        for rate in [0, -1, i32::MIN] {
            let mut strain = Strain::new(UnderLoad::default());
            let start = Instant::now();
            for at in (0..300).map(|frame| Duration::from_millis(frame * 50)) {
                let begun = Begun {
                    at: start,
                    looks: true,
                    animations: true,
                };
                assert_eq!(strain.completed(begun, rate, start + at), None);
            }
        }
        assert_eq!(in_time(i32::MAX), Some(Duration::from_nanos(698)));
    }
}

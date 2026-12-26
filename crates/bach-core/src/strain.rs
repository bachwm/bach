use std::time::{Duration, Instant};

use bach_status::EFFECTS;

const WINDOW: Duration = Duration::from_secs(1);
const FEWEST: u32 = 3;
const HALF_THE_FIRST_REST: u32 = 5;
const LONGEST_REST: u32 = 320;
const TRUSTED_WINDOWS: u32 = 60;

pub fn said(effects: bool) -> String {
    if effects {
        "the graphics card keeps up again; every effect is drawn".to_string()
    } else {
        format!("the graphics card is late with its frames; {EFFECTS} are left out")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Begun {
    at: Instant,
    pub effects: bool,
}

impl Begun {
    pub fn at(at: Instant) -> Begun {
        Begun { at, effects: false }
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
    effects: bool,
    counted: Option<Counted>,
    heavy: bool,
    calm: u32,
    rest: u32,
}

impl Default for Strain {
    fn default() -> Strain {
        Strain {
            effects: true,
            counted: None,
            heavy: false,
            calm: 0,
            rest: HALF_THE_FIRST_REST,
        }
    }
}

impl Strain {
    pub fn effects(&self) -> bool {
        self.effects
    }

    pub fn completed(&mut self, begun: Begun, refresh_mhz: i32, now: Instant) -> Option<bool> {
        let in_time = in_time(refresh_mhz)?;
        let took = now.saturating_duration_since(begun.at);
        let mut counted = self.counted.unwrap_or_else(|| Counted::since(now));
        let mut changed = None;
        let passed = now.saturating_duration_since(counted.since);
        if passed >= WINDOW {
            changed = self.window(counted);
            counted = Counted::since(counted.since + WINDOW);
        }
        if passed >= WINDOW * 2 {
            self.heavy = false;
            counted = Counted::since(now);
        }
        counted.frames = counted.frames.saturating_add(1);
        counted.late = counted.late.saturating_add(u32::from(took > in_time));
        counted.effects |= begun.effects;
        self.counted = Some(counted);
        changed
    }

    fn window(&mut self, counted: Counted) -> Option<bool> {
        if counted.frames < FEWEST {
            self.heavy = false;
            return None;
        }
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
            strain: Strain::default(),
            now: Instant::now(),
            turned: Vec::new(),
        }
    }

    impl Screen {
        fn took(&mut self, took: Duration, effects: bool) {
            let begun = Begun {
                at: self.now - took,
                effects,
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
            assert!(!self.strain.effects());
        }

        fn calm_until_back(&mut self) -> u32 {
            let mut calm = 0;
            while !self.strain.effects() {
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
            assert_eq!(screen.strain.effects(), wanted, "{every}");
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
    fn a_heavy_second_starts_the_calm_over_and_a_time_without_frames_does_not_count() {
        let mut screen = screen();
        screen.drops();
        for _ in 0..20 {
            screen.seconds(7, false, false);
            screen.seconds(1, true, false);
        }
        for _ in 0..20 {
            screen.now += Duration::from_secs(60);
            screen.took(PERIOD, false);
        }
        assert_eq!(screen.turned, [false]);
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
            assert_eq!(screen.strain.effects(), wanted, "{took:?}");
        }
    }

    #[test]
    fn a_screen_without_a_rate_counts_nothing() {
        for rate in [0, -1, i32::MIN] {
            let mut strain = Strain::default();
            let start = Instant::now();
            for at in (0..300).map(|frame| Duration::from_millis(frame * 50)) {
                let begun = Begun {
                    at: start,
                    effects: true,
                };
                assert_eq!(strain.completed(begun, rate, start + at), None);
            }
        }
        assert_eq!(in_time(i32::MAX), Some(Duration::from_nanos(698)));
    }
}

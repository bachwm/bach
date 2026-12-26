use std::time::Duration;

use crate::run::LEAD;
use crate::score::EIGHTHS_A_SECOND;

const LONGEST_STEP: f64 = 0.25;
const FAR_BEHIND: f64 = 0.4;
const STANDS_STILL: f64 = 0.3;
const EVENED_OUT: f64 = 2.0;

pub struct Clock {
    seconds: f64,
    heard: Option<f64>,
    unchanged: f64,
}

impl Default for Clock {
    fn default() -> Clock {
        Clock {
            seconds: -LEAD / EIGHTHS_A_SECOND,
            heard: None,
            unchanged: 0.0,
        }
    }
}

impl Clock {
    pub fn goes_on(&mut self, passed: Duration, heard: Option<f64>) {
        let passed = passed.as_secs_f64().min(LONGEST_STEP);
        self.seconds += passed;
        if heard == self.heard {
            self.unchanged += passed;
        } else {
            self.unchanged = 0.0;
        }
        self.heard = heard;
        let Some(heard) = heard.filter(|_| self.unchanged < STANDS_STILL) else {
            return;
        };
        let behind = heard - self.seconds;
        if behind > FAR_BEHIND {
            self.seconds = heard;
        } else {
            let nudge = behind * (passed * EVENED_OUT).min(1.0);
            self.seconds += nudge.max(-passed / 2.0);
        }
    }

    pub fn heard_beat(&self) -> f64 {
        let heard = self.heard.filter(|_| self.unchanged < STANDS_STILL);
        heard.map_or(self.seconds, |heard| heard.max(self.seconds)) * EIGHTHS_A_SECOND
    }

    pub fn beat(&self) -> f64 {
        self.seconds * EIGHTHS_A_SECOND
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(20);

    #[test]
    fn it_comes_to_what_is_heard_and_never_runs_backwards() {
        let mut clock = Clock::default();
        let mut heard = clock.seconds - 0.2;
        for _ in 0..200 {
            heard += 0.02;
            let before = clock.beat();
            clock.goes_on(FRAME, Some(heard));
            assert!(clock.beat() > before);
        }
        assert!((clock.seconds - heard).abs() < 0.005);
    }

    #[test]
    fn it_goes_on_without_sound_and_with_sound_that_stands_still() {
        for heard in [None, Some(-1.25)] {
            let mut clock = Clock::default();
            for _ in 0..3200 {
                clock.goes_on(FRAME, heard);
            }
            assert!(clock.seconds > 60.0, "{}", clock.seconds);
        }
    }

    #[test]
    fn a_long_stop_does_not_skip_the_music() {
        let mut clock = Clock::default();
        let before = clock.seconds;
        clock.goes_on(Duration::from_secs(20), None);
        assert!(clock.seconds - before <= LONGEST_STEP);
    }

    #[test]
    fn after_a_slow_frame_it_catches_up_with_the_sound() {
        let mut clock = Clock::default();
        let mut heard = clock.seconds;
        for passed in [20_u32, 20, 1000, 20, 20] {
            heard += f64::from(passed) / 1000.0;
            clock.goes_on(Duration::from_millis(passed.into()), Some(heard));
        }
        assert!((clock.seconds - heard).abs() < 0.05);
    }

    #[test]
    fn it_waits_for_sound_that_comes_back_late() {
        let mut clock = Clock::default();
        let mut heard = clock.seconds;
        for frame in 0..400 {
            if !(50..100).contains(&frame) {
                heard += 0.02;
            }
            let before = clock.seconds;
            clock.goes_on(FRAME, Some(heard));
            assert!(clock.seconds > before);
        }
        assert!((clock.seconds - heard).abs() < 0.05);
    }
}

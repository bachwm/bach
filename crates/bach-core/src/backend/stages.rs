use std::time::{Duration, Instant};

use crate::backend::showing::Handed;

const WEIGHT: u32 = 16;
const STRETCH: u32 = 120;
const LATE_MOST: u32 = STRETCH / 20;

#[derive(Default)]
pub struct Stages {
    begun: Option<Instant>,
    whole: Option<Instant>,
    sent: Option<Instant>,
    drawn: Duration,
    read: Duration,
    waited: Duration,
    carried: Duration,
    heard: Duration,
    any: bool,
    pictures: u32,
    late: u32,
    stretches: u32,
    slow: u32,
}

impl Stages {
    pub fn begins(&mut self, now: Instant) {
        self.begun = Some(now);
        self.whole = Some(now);
    }

    pub fn is_drawn(&mut self, now: Instant) {
        if let Some(begun) = self.begun.take() {
            leans(&mut self.drawn, now.saturating_duration_since(begun));
        }
    }

    pub fn is_read(&mut self, since: Instant, now: Instant) {
        leans(&mut self.read, now.saturating_duration_since(since));
        self.sent = Some(now);
    }

    pub fn is_carried(&mut self, handed: Handed, refresh: Duration) {
        let Handed { begun, done } = handed;
        if let Some(sent) = self.sent.take() {
            leans(&mut self.waited, begun.saturating_duration_since(sent));
            leans(&mut self.carried, done.saturating_duration_since(begun));
        }
        if let Some(begun) = self.whole.take() {
            self.counts(done.saturating_duration_since(begun) > refresh);
        }
    }

    fn counts(&mut self, late: bool) {
        self.pictures += 1;
        self.late += u32::from(late);
        if self.pictures == STRETCH {
            self.stretches = self.stretches.saturating_add(1);
            self.slow = self.slow.saturating_add(u32::from(self.late > LATE_MOST));
            (self.pictures, self.late) = (0, 0);
        }
    }

    pub fn is_heard(&mut self, shown: Duration, now: Duration) {
        leans(&mut self.heard, now.saturating_sub(shown));
        self.any = true;
    }

    pub fn told(&self) -> Option<bach_status::Stages> {
        let micros = |time: Duration| u32::try_from(time.as_micros()).unwrap_or(u32::MAX);
        self.any.then(|| bach_status::Stages {
            drawn: micros(self.drawn),
            read: micros(self.read),
            waited: micros(self.waited),
            carried: micros(self.carried),
            heard: micros(self.heard),
            stretches: self.stretches,
            slow: self.slow,
        })
    }
}

fn leans(average: &mut Duration, newest: Duration) {
    *average = if average.is_zero() {
        newest
    } else {
        (*average * (WEIGHT - 1) + newest) / WEIGHT
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_stage_has_its_own_time_and_follows_what_is_measured() {
        let start = Instant::now();
        let after = |millis| start + Duration::from_millis(millis);
        let handed = |begun, done| Handed {
            begun: after(begun),
            done: after(done),
        };
        let mut stages = Stages::default();
        assert_eq!(stages.told(), None);
        for millis in [4, 20] {
            stages.begins(start);
            stages.is_drawn(after(millis));
            stages.is_read(after(30), after(31));
            stages.is_carried(handed(34, 42), Duration::from_millis(16));
            stages.is_carried(handed(80, 90), Duration::from_millis(16));
            stages.is_heard(Duration::from_millis(50), Duration::from_millis(52));
        }
        let told = bach_status::Stages {
            drawn: 5_000,
            read: 1_000,
            waited: 3_000,
            carried: 8_000,
            heard: 2_000,
            stretches: 0,
            slow: 0,
        };
        assert_eq!(stages.told(), Some(told));
    }

    #[test]
    fn a_stretch_is_slow_when_more_than_one_in_twenty_pictures_takes_longer_than_a_refresh() {
        let start = Instant::now();
        let refresh = Duration::from_millis(16);
        let mut stages = Stages {
            any: true,
            ..Stages::default()
        };
        for late in [LATE_MOST, LATE_MOST + 1] {
            for picture in 0..STRETCH {
                stages.begins(start);
                let took = if picture < late { 17 } else { 16 };
                let done = start + Duration::from_millis(took);
                stages.is_carried(Handed { begun: start, done }, refresh);
            }
        }
        let told = stages.told().unwrap();
        assert_eq!((told.slow, told.stretches), (1, 2));
    }
}

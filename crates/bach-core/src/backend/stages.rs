use std::time::{Duration, Instant};

use bach_model::draws_ahead;

use crate::backend::showing::Handed;

const WEIGHT: u32 = 16;
const STRETCH: u32 = 120;
const LATE_MOST: u32 = STRETCH / 20;

struct Sent {
    at: Instant,
    prepared: Duration,
    ahead: bool,
    wakes: bool,
}

#[derive(Default)]
pub struct Stages {
    begun: Option<Instant>,
    ahead: bool,
    wakes: bool,
    prepared: Duration,
    sent: Option<Sent>,
    given: Duration,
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
    pub fn begins(&mut self, now: Instant, ahead: bool, wakes: bool) {
        self.begun = Some(now);
        self.ahead = ahead;
        self.wakes = wakes;
    }

    pub fn is_given(&mut self, now: Instant) {
        if let Some(begun) = self.begun {
            leans(&mut self.given, now.saturating_duration_since(begun));
        }
    }

    pub fn is_drawn(&mut self, now: Instant) {
        if let Some(begun) = self.begun {
            leans(&mut self.drawn, now.saturating_duration_since(begun));
        }
    }

    pub fn is_read(&mut self, since: Instant, now: Instant) {
        leans(&mut self.read, now.saturating_duration_since(since));
        let begun = self.begun.take().unwrap_or(since);
        self.prepared = now.saturating_duration_since(begun);
    }

    pub fn is_sent(&mut self, at: Instant) {
        self.sent = Some(Sent {
            at,
            prepared: self.prepared,
            ahead: self.ahead,
            wakes: self.wakes,
        });
    }

    pub fn goes_ahead(&self, refresh: Duration) -> bool {
        let own = self.given + self.read;
        draws_ahead(own, self.drawn + self.read + self.carried, refresh)
    }

    pub fn is_carried(&mut self, handed: Handed, refresh: Duration) {
        let Handed { begun, done } = handed;
        if let Some(sent) = self.sent.take() {
            leans(&mut self.waited, begun.saturating_duration_since(sent.at));
            leans(&mut self.carried, done.saturating_duration_since(begun));
            let shown = done.saturating_duration_since(sent.at);
            let took = if sent.ahead {
                sent.prepared.max(shown)
            } else {
                sent.prepared + shown
            };
            if !sent.wakes {
                self.counts(took > refresh);
            }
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
            ahead: self.ahead,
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
            stages.begins(start, false, false);
            stages.is_drawn(after(millis));
            stages.is_read(after(30), after(31));
            stages.is_sent(after(31));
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
            ahead: false,
        };
        assert_eq!(stages.told(), Some(told));
    }

    #[test]
    fn a_card_that_draws_for_long_does_not_keep_bach_from_drawing_ahead() {
        let start = Instant::now();
        let after = |millis| start + Duration::from_millis(millis);
        for (given, drawn, ahead) in [(2, 18, true), (2, 30, true), (18, 18, false)] {
            let mut stages = Stages::default();
            stages.begins(start, false, false);
            stages.is_given(after(given));
            stages.is_drawn(after(drawn));
            stages.is_read(after(drawn), after(drawn + 3));
            let refresh = Duration::from_millis(16);
            assert_eq!(stages.goes_ahead(refresh), ahead, "{given} {drawn}");
        }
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
                stages.begins(start, false, false);
                stages.is_read(start, start);
                stages.is_sent(start);
                let took = if picture < late { 17 } else { 16 };
                let done = start + Duration::from_millis(took);
                stages.is_carried(Handed { begun: start, done }, refresh);
            }
        }
        let told = stages.told().unwrap();
        assert_eq!((told.slow, told.stretches), (1, 2));
    }

    #[test]
    fn a_picture_after_a_rest_counts_for_no_stretch() {
        let start = Instant::now();
        let after = |millis| start + Duration::from_millis(millis);
        let mut stages = Stages::default();
        for (wakes, pictures) in [(true, 0), (false, 1), (true, 1)] {
            stages.begins(start, false, wakes);
            stages.is_read(after(10), after(11));
            stages.is_sent(after(11));
            let (begun, done) = (after(11), after(20));
            stages.is_carried(Handed { begun, done }, Duration::from_millis(16));
            assert_eq!((stages.pictures, stages.late), (pictures, pictures));
        }
    }

    #[test]
    fn a_picture_drawn_ahead_is_late_only_when_one_of_its_halves_is() {
        let start = Instant::now();
        let after = |millis| start + Duration::from_millis(millis);
        let refresh = Duration::from_millis(16);
        for (ahead, prepared, done, late) in [
            (false, 14, 26, 1),
            (true, 14, 26, 0),
            (true, 17, 26, 1),
            (true, 14, 31, 1),
        ] {
            let mut stages = Stages::default();
            stages.begins(start, ahead, false);
            stages.is_drawn(after(10));
            stages.is_read(after(10), after(prepared));
            stages.is_sent(after(prepared));
            let begun = after(prepared);
            let done = after(done);
            stages.is_carried(Handed { begun, done }, refresh);
            assert_eq!(stages.late, late, "{ahead} {prepared}");
        }
    }
}

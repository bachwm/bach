use std::time::{Duration, Instant};

pub const GIVE_BACK: Duration = Duration::from_secs(5);
pub const AGAIN: Duration = Duration::from_secs(1);
pub const TRIES: u32 = 10;

#[derive(Debug, Default)]
pub struct Switching {
    own: Option<i32>,
    asked: Option<i32>,
    waiting: Option<(i32, Instant)>,
    owed: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Back {
    Again(Instant),
    GiveUp,
}

impl Switching {
    pub fn from(own: Option<i32>) -> Self {
        Self {
            own,
            ..Self::default()
        }
    }

    pub fn asked(&mut self, vt: i32) {
        self.asked = Some(vt).filter(|vt| self.own != Some(*vt));
    }

    pub fn due(&mut self, seat_active: bool) -> Option<i32> {
        let vt = self.asked.take()?;
        (seat_active && self.waiting.is_none() && self.owed.is_none()).then_some(vt)
    }

    pub fn sent(&mut self, vt: i32, now: Instant) -> Instant {
        let until = now.checked_add(GIVE_BACK).unwrap_or(now);
        self.waiting = Some((vt, until));
        until
    }

    pub fn paused(&mut self) {
        self.asked = None;
        self.waiting = None;
        self.owed = None;
    }

    pub fn overdue(&mut self, now: Instant) -> Option<i32> {
        match self.waiting {
            Some((vt, until)) if now >= until => {
                self.waiting = None;
                Some(vt)
            }
            _ => None,
        }
    }

    pub fn owes_back(&self) -> bool {
        self.owed.is_some()
    }

    pub fn back_failed(&mut self, now: Instant) -> Back {
        let tries = self.owed.unwrap_or(0).saturating_add(1);
        if tries >= TRIES {
            self.owed = None;
            return Back::GiveUp;
        }
        self.owed = Some(tries);
        Back::Again(now.checked_add(AGAIN).unwrap_or(now))
    }

    pub fn back_given(&mut self) {
        self.owed = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_asked_by_the_keys_is_sent_once_after_the_turn() {
        let mut switching = Switching::default();
        assert_eq!(switching.due(true), None);
        switching.asked(2);
        assert_eq!(switching.due(true), Some(2));
        assert_eq!(switching.due(true), None);
    }

    #[test]
    fn the_key_of_the_console_that_shows_bach_does_nothing() {
        let mut switching = Switching::from(Some(1));
        switching.asked(1);
        assert_eq!(switching.due(true), None);
        switching.asked(2);
        assert_eq!(switching.due(true), Some(2));
    }

    #[test]
    fn no_switch_is_sent_while_the_seat_is_away() {
        let mut switching = Switching::default();
        switching.asked(2);
        assert_eq!(switching.due(false), None);
        assert_eq!(switching.due(true), None);
    }

    #[test]
    fn no_second_switch_is_sent_while_one_waits_for_the_seat() {
        let mut switching = Switching::default();
        let now = Instant::now();
        switching.asked(2);
        let vt = switching.due(true);
        assert_eq!(vt, Some(2));
        switching.sent(2, now);
        switching.asked(3);
        assert_eq!(switching.due(true), None);
    }

    #[test]
    fn the_keyboards_come_back_when_the_seat_never_takes_the_session_away() {
        let mut switching = Switching::default();
        let now = Instant::now();
        let until = switching.sent(4, now);
        assert_eq!(until, now + GIVE_BACK);
        assert_eq!(switching.overdue(now), None);
        assert_eq!(switching.overdue(until - Duration::from_millis(1)), None);
        assert_eq!(switching.overdue(until), Some(4));
        assert_eq!(switching.overdue(until), None);
        switching.asked(4);
        assert_eq!(switching.due(true), Some(4));
    }

    #[test]
    fn the_seat_taking_the_session_away_ends_the_wait() {
        let mut switching = Switching::default();
        let now = Instant::now();
        let until = switching.sent(4, now);
        switching.paused();
        assert_eq!(switching.overdue(until), None);
        switching.asked(5);
        switching.paused();
        assert_eq!(switching.due(true), None);
    }

    #[test]
    fn keyboards_that_do_not_come_back_are_tried_again_until_they_do() {
        let mut switching = Switching::default();
        let now = Instant::now();
        let until = switching.sent(3, now);
        assert_eq!(switching.overdue(until), Some(3));
        assert!(!switching.owes_back());
        assert_eq!(switching.back_failed(until), Back::Again(until + AGAIN));
        assert!(switching.owes_back());
        switching.asked(2);
        assert_eq!(switching.due(true), None);
        switching.back_given();
        assert!(!switching.owes_back());
        switching.asked(2);
        assert_eq!(switching.due(true), Some(2));
    }

    #[test]
    fn the_tries_to_take_the_keyboards_back_are_bounded() {
        let mut switching = Switching::default();
        let now = Instant::now();
        for _ in 1..TRIES {
            assert_eq!(switching.back_failed(now), Back::Again(now + AGAIN));
        }
        assert_eq!(switching.back_failed(now), Back::GiveUp);
        assert!(!switching.owes_back());
        assert_eq!(switching.back_failed(now), Back::Again(now + AGAIN));
    }

    #[test]
    fn a_pause_ends_the_tries_to_take_the_keyboards_back() {
        let mut switching = Switching::default();
        let now = Instant::now();
        assert_eq!(switching.back_failed(now), Back::Again(now + AGAIN));
        switching.paused();
        assert!(!switching.owes_back());
    }
}

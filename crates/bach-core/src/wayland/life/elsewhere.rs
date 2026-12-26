use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::control::Login;

const FIRST_LOOK: Duration = Duration::from_secs(3);
const LOOKS_EVERY: Duration = Duration::from_secs(60);
const SAYS_NO_EVERY: Duration = Duration::from_secs(60);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LONGEST_RETRY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Lock(u64),
    Look(u64),
    Again,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Word {
    Lock,
    Unlock,
}

#[derive(Default)]
pub(super) struct Elsewhere {
    away: bool,
    locks: bool,
    refused: BTreeMap<Word, Instant>,
    looks_at: Option<Instant>,
    failures: u32,
    again_at: Option<Instant>,
    round: u64,
    open: Vec<Login>,
}

impl Elsewhere {
    pub(super) fn away(&mut self, away: bool) {
        self.away = away;
    }

    pub(super) fn locked(&mut self, now: Instant) {
        self.round += 1;
        self.starts_over();
        self.locks = !self.away;
        self.looks_at = Some(now + FIRST_LOOK);
        self.open.clear();
    }

    pub(super) fn opened(&mut self) {
        self.locks = false;
        if self.looks_at.take().is_some() {
            self.starts_over();
        }
    }

    fn starts_over(&mut self) {
        self.failures = 0;
        self.again_at = None;
    }

    pub(super) fn asks(&mut self, now: Instant) -> Option<Ask> {
        if std::mem::take(&mut self.locks) {
            return Some(Ask::Lock(self.round));
        }
        if self.again_at.take_if(|at| now >= *at).is_some() {
            return Some(Ask::Again);
        }
        self.looks_at.filter(|at| now >= *at)?;
        self.looks_at = Some(now + LOOKS_EVERY);
        Some(Ask::Look(self.round))
    }

    pub(super) fn failed(&mut self, now: Instant) {
        if self.again_at.is_some() {
            return;
        }
        let wait = FIRST_RETRY.saturating_mul(2_u32.saturating_pow(self.failures));
        self.again_at = Some(now + wait.min(LONGEST_RETRY));
        self.failures = self.failures.saturating_add(1);
    }

    pub(super) fn found(&mut self, round: u64, open: Vec<Login>) {
        if round == self.round {
            self.open = open;
        }
    }

    pub(super) fn open(&self) -> &[Login] {
        &self.open
    }

    pub(super) fn says_no(&mut self, word: Word, now: Instant) -> bool {
        let lately = self
            .refused
            .get(&word)
            .is_some_and(|said| now < *said + SAYS_NO_EVERY);
        if !lately {
            self.refused.insert(word, now);
        }
        !lately
    }

    pub(super) fn due(&self) -> Option<Instant> {
        [self.looks_at, self.again_at].into_iter().flatten().min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(elsewhere: &mut Elsewhere, now: Instant) -> Vec<Ask> {
        std::iter::from_fn(|| elsewhere.asks(now)).collect()
    }

    #[test]
    fn a_lock_in_front_asks_the_others_to_lock_once_and_looks_at_them_until_it_is_opened() {
        let start = Instant::now();
        let mut elsewhere = Elsewhere::default();
        assert_eq!(asked(&mut elsewhere, start), []);
        assert_eq!(elsewhere.due(), None);
        elsewhere.locked(start);
        assert_eq!(asked(&mut elsewhere, start), [Ask::Lock(1)]);
        assert_eq!(elsewhere.due(), Some(start + FIRST_LOOK));
        assert_eq!(asked(&mut elsewhere, start + FIRST_LOOK), [Ask::Look(1)]);
        assert_eq!(asked(&mut elsewhere, start + LOOKS_EVERY), []);
        let again = start + FIRST_LOOK + LOOKS_EVERY;
        assert_eq!(asked(&mut elsewhere, again), [Ask::Look(1)]);
        assert_eq!(
            asked(&mut elsewhere, again + 10 * LOOKS_EVERY),
            [Ask::Look(1)],
            "looks that were missed are not made up for"
        );
        elsewhere.opened();
        assert_eq!(asked(&mut elsewhere, again + 20 * LOOKS_EVERY), []);
        assert_eq!(elsewhere.due(), None);
    }

    #[test]
    fn a_lock_behind_another_console_asks_nobody_and_looks_all_the_same() {
        let start = Instant::now();
        let mut elsewhere = Elsewhere::default();
        elsewhere.away(true);
        elsewhere.locked(start);
        assert_eq!(asked(&mut elsewhere, start), []);
        assert_eq!(asked(&mut elsewhere, start + FIRST_LOOK), [Ask::Look(1)]);
    }

    #[test]
    fn a_refusal_is_said_at_most_once_a_minute_for_each_word() {
        let start = Instant::now();
        let mut elsewhere = Elsewhere::default();
        assert!(elsewhere.says_no(Word::Lock, start));
        assert!(elsewhere.says_no(Word::Unlock, start));
        for second in 1..60 {
            let now = start + Duration::from_secs(second);
            assert!(!elsewhere.says_no(Word::Lock, now));
            assert!(!elsewhere.says_no(Word::Unlock, now));
        }
        assert!(elsewhere.says_no(Word::Lock, start + SAYS_NO_EVERY));
        assert!(!elsewhere.says_no(Word::Lock, start + SAYS_NO_EVERY));
    }

    #[test]
    fn what_was_found_stays_until_the_next_lock_and_an_ask_goes_with_the_opening() {
        let start = Instant::now();
        let mut elsewhere = Elsewhere::default();
        elsewhere.locked(start);
        let found = vec![Login {
            session: "7".to_string(),
            console: Some(3),
        }];
        elsewhere.found(1, found.clone());
        elsewhere.opened();
        assert_eq!(asked(&mut elsewhere, start), []);
        assert_eq!(elsewhere.open(), found);
        elsewhere.locked(start);
        assert!(elsewhere.open().is_empty());
        elsewhere.found(1, found.clone());
        assert!(elsewhere.open().is_empty(), "found under the lock before");
        elsewhere.found(2, found.clone());
        assert_eq!(elsewhere.open(), found);
    }

    #[test]
    fn what_logind_refused_is_asked_again_after_pauses_that_grow() {
        let start = Instant::now();
        let mut elsewhere = Elsewhere::default();
        let mut now = start;
        for pause in [1, 2, 4, 8, 16, 32, 60, 60] {
            elsewhere.failed(now);
            elsewhere.failed(now);
            now += Duration::from_secs(pause);
            assert_eq!(elsewhere.due(), Some(now));
            assert_eq!(asked(&mut elsewhere, now - Duration::from_millis(1)), []);
            assert_eq!(asked(&mut elsewhere, now), [Ask::Again]);
            assert_eq!(elsewhere.due(), None);
        }
    }

    #[test]
    fn a_lock_and_an_opening_do_not_wait_for_what_was_refused_before_them() {
        let start = Instant::now();
        let mut elsewhere = Elsewhere::default();
        let mut now = start;
        let mut refused_often = |elsewhere: &mut Elsewhere| {
            for _ in 0..8 {
                elsewhere.failed(now);
                now = elsewhere.again_at.unwrap();
                asked(elsewhere, now);
            }
            elsewhere.failed(now);
            assert_eq!(elsewhere.again_at, Some(now + LONGEST_RETRY));
            now
        };
        let now = refused_often(&mut elsewhere);
        elsewhere.opened();
        assert_eq!(
            elsewhere.again_at,
            Some(now + LONGEST_RETRY),
            "a session that was open starts nothing over"
        );
        elsewhere.locked(now);
        assert_eq!(elsewhere.again_at, None);
        elsewhere.failed(now);
        assert_eq!(elsewhere.again_at, Some(now + FIRST_RETRY));
        let now = refused_often(&mut elsewhere);
        elsewhere.opened();
        assert_eq!(elsewhere.due(), None);
        elsewhere.failed(now);
        assert_eq!(elsewhere.due(), Some(now + FIRST_RETRY));
    }
}

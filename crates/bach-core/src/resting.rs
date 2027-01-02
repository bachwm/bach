use std::time::{Duration, Instant};

pub const SIGN_OF_LIFE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Draw,
    Again,
    Rest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Now,
    At(Instant),
}

#[derive(Debug)]
pub struct Resting<T> {
    drawn: Option<(T, Instant)>,
    signed: Option<Instant>,
    tried: Option<u64>,
    rests: bool,
}

impl<T> Default for Resting<T> {
    fn default() -> Resting<T> {
        Resting {
            drawn: None,
            signed: None,
            tried: None,
            rests: false,
        }
    }
}

impl<T: PartialEq> Resting<T> {
    pub fn next(&mut self, wanted: &T, now: Instant) -> Next {
        let same = self.drawn.as_ref().filter(|(drawn, _)| drawn == wanted);
        let next = match same {
            None => Next::Draw,
            Some((_, at)) if now.saturating_duration_since(*at) < SIGN_OF_LIFE => Next::Rest,
            Some(_) => Next::Again,
        };
        self.rests = next == Next::Rest;
        next
    }

    pub fn rests(&self) -> bool {
        self.rests
    }

    pub fn drew(&mut self, shown: T, now: Instant, waiting: Option<u64>) {
        self.drawn = Some((shown, now));
        self.signed = Some(now);
        self.tried = waiting;
        self.rests = false;
    }

    pub fn has_tried(&self, waiting: Option<u64>) -> bool {
        waiting <= self.tried
    }

    pub fn forget(&mut self) {
        self.drawn = None;
        self.tried = None;
        self.rests = false;
    }

    pub fn sign(&mut self, refresh_mhz: i32, now: Instant) -> Sign {
        let refresh = one_refresh(refresh_mhz);
        let last = self.signed.unwrap_or(now);
        let since = now.saturating_duration_since(last).as_nanos();
        let passed = since / refresh.as_nanos().max(1);
        if passed == 0 && self.signed.is_some() {
            return Sign::At(last + refresh);
        }
        let refreshes = u32::try_from(passed).ok();
        let on_time = refreshes.and_then(|passed| last.checked_add(refresh.checked_mul(passed)?));
        self.signed = Some(on_time.unwrap_or(now));
        Sign::Now
    }
}

pub fn one_refresh(refresh_mhz: i32) -> Duration {
    let rate = u64::try_from(refresh_mhz).ok().filter(|rate| *rate > 0);
    Duration::from_nanos(1_000_000_000_000 / rate.unwrap_or(60_000))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> Instant {
        use std::sync::OnceLock;
        static BEGUN: OnceLock<Instant> = OnceLock::new();
        *BEGUN.get_or_init(Instant::now) + Duration::from_millis(ms)
    }

    #[test]
    fn a_screen_rests_only_while_it_shows_what_it_should() {
        let mut rest = Resting::default();
        assert_eq!(rest.next(&"a", at(0)), Next::Draw);
        rest.drew("a", at(0), None);
        assert_eq!(rest.next(&"a", at(16)), Next::Rest);
        assert!(rest.rests());
        assert_eq!(rest.next(&"b", at(20)), Next::Draw);
        assert!(!rest.rests());
        assert_eq!(rest.next(&"a", at(21)), Next::Rest);
    }

    #[test]
    fn a_frame_that_was_not_shown_is_drawn_again() {
        let mut rest = Resting::default();
        rest.drew("a", at(0), None);
        assert_eq!(rest.next(&"a", at(1)), Next::Rest);
        rest.forget();
        assert!(!rest.rests());
        assert_eq!(rest.next(&"a", at(2)), Next::Draw);
    }

    #[test]
    fn who_waits_for_a_frame_and_was_not_in_the_last_one_is_not_drawn_for_again() {
        let mut rest = Resting::default();
        assert!(rest.has_tried(None));
        assert!(!rest.has_tried(Some(1)));
        rest.drew("a", at(0), Some(5));
        assert!(rest.has_tried(None));
        assert!(rest.has_tried(Some(5)));
        assert!(!rest.has_tried(Some(6)));
        rest.drew("a", at(16), Some(6));
        assert!(rest.has_tried(Some(5)));
        rest.forget();
        assert!(!rest.has_tried(Some(5)));
    }

    #[test]
    fn a_resting_screen_gives_a_sign_of_life_every_ten_seconds() {
        let mut rest = Resting::default();
        rest.drew("a", at(5), None);
        assert_eq!(rest.next(&"a", at(10_004)), Next::Rest);
        assert_eq!(rest.next(&"a", at(10_005)), Next::Again);
        assert!(!rest.rests());
        rest.drew("a", at(10_005), None);
        assert_eq!(rest.next(&"a", at(20_004)), Next::Rest);
    }

    fn signs_in_ten_seconds(refresh_mhz: i32, looks_every: Duration) -> usize {
        let mut rest = Resting::default();
        let (begun, ended) = (at(0), at(10_000));
        rest.drew("a", begun, None);
        let mut look = begun + looks_every;
        let mut now = begun;
        let mut signs = 0;
        while now < ended {
            let next = match rest.sign(refresh_mhz, now) {
                Sign::Now => {
                    signs += 1;
                    now
                }
                Sign::At(at) => at.min(look),
            };
            if next >= look {
                look += looks_every;
            }
            now = next.max(now);
        }
        signs
    }

    #[test]
    fn apps_on_a_resting_screen_are_asked_once_for_each_refresh_however_often_bach_looks() {
        for (refresh_mhz, wanted) in [(60_000, 600), (144_000, 1_440), (30_000, 300), (0, 600)] {
            for looks_every in [1, 5, 16, 1_000].map(Duration::from_millis) {
                let signs = signs_in_ten_seconds(refresh_mhz, looks_every);
                assert!(
                    (wanted - 1..=wanted).contains(&signs),
                    "{signs} signs at {refresh_mhz} mHz with a look every {looks_every:?}"
                );
            }
        }
    }

    #[test]
    fn an_app_that_asks_late_is_answered_at_once_and_then_at_the_next_refresh() {
        let mut rest = Resting::default();
        assert_eq!(rest.sign(50_000, at(0)), Sign::Now);
        assert_eq!(rest.sign(50_000, at(1)), Sign::At(at(20)));
        assert_eq!(rest.sign(50_000, at(20)), Sign::Now);
        assert_eq!(rest.sign(50_000, at(115)), Sign::Now);
        assert_eq!(rest.sign(50_000, at(116)), Sign::At(at(120)));
        rest.drew("a", at(118), None);
        assert_eq!(rest.sign(50_000, at(121)), Sign::At(at(138)));
    }
}

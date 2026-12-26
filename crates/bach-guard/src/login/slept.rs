use rustix::io;
use rustix::time::{ClockId, DynamicClockId, Timespec, clock_gettime, clock_gettime_dynamic};

pub type Time = u64;

const A_SLEEP_MS: Time = 50;
const ONE_READING_MS: Time = 1;
const READINGS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slept(Time);

impl Slept {
    pub fn so_far() -> Option<Slept> {
        Slept::read(&mut awake, &mut since_boot)
    }

    fn read(
        awake: &mut dyn FnMut() -> Time,
        since_boot: &mut dyn FnMut() -> Option<Time>,
    ) -> Option<Slept> {
        for _ in 0..READINGS {
            let before = awake();
            let whole = since_boot()?;
            if awake().checked_sub(before)? <= ONE_READING_MS {
                return Some(Slept(whole.saturating_sub(before)));
            }
        }
        None
    }

    pub fn from_text(text: &str) -> Option<Slept> {
        let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        digits.then(|| text.parse().ok().map(Slept))?
    }

    pub fn text(self) -> String {
        self.0.to_string()
    }

    pub fn since(self, now: Option<Slept>) -> bool {
        now.is_none_or(|now| now.0.abs_diff(self.0) >= A_SLEEP_MS)
    }
}

pub fn awake() -> Time {
    milliseconds(clock_gettime(ClockId::Monotonic)).unwrap_or(Time::MAX)
}

fn since_boot() -> Option<Time> {
    let read: io::Result<Timespec> = clock_gettime_dynamic(DynamicClockId::Boottime);
    milliseconds(read.ok()?)
}

fn milliseconds(time: Timespec) -> Option<Time> {
    let [seconds, nanoseconds] = [time.tv_sec, time.tv_nsec].map(Time::try_from);
    Some(seconds.ok()?.checked_mul(1_000)? + nanoseconds.ok()? / 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sleep_shows_and_a_small_difference_does_not() {
        let note = Slept(4_000);
        for (now, slept) in [
            (Some(Slept(4_000)), false),
            (Some(Slept(4_049)), false),
            (Some(Slept(3_951)), false),
            (Some(Slept(4_050)), true),
            (Some(Slept(90_000)), true),
            (Some(Slept(0)), true),
            (None, true),
        ] {
            assert_eq!(note.since(now), slept, "{now:?}");
        }
    }

    #[test]
    fn a_reading_that_was_interrupted_is_taken_again() {
        let mut clock = [100, 107, 200, 201].into_iter();
        let read = Slept::read(&mut || clock.next().expect("a reading"), &mut || {
            Some(5_200)
        });
        assert_eq!(read, Some(Slept(5_000)));
    }

    #[test]
    fn clocks_that_cannot_be_read_give_no_note() {
        assert_eq!(Slept::read(&mut || 5, &mut || None), None);
        let mut slow = 0;
        let read = Slept::read(
            &mut || {
                slow += 10;
                slow
            },
            &mut || Some(5),
        );
        assert_eq!(read, None);
    }

    #[test]
    fn a_note_goes_through_text_and_the_real_clocks_agree_with_it() {
        let note = Slept::so_far().expect("the clocks of this machine");
        let told = Slept::from_text(&note.text()).expect("a note");
        assert_eq!(told, note);
        assert!(!told.since(Slept::so_far()));
        for text in ["", "-1", "+1", "1 ", "x", "99999999999999999999999"] {
            assert_eq!(Slept::from_text(text), None, "{text}");
        }
    }
}

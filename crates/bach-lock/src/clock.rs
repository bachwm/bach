use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bach_kit::look::Faces;
use bach_locale::{Dates, Time};
use rustix::io::Errno;
use rustix::time::{
    Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, timerfd_create,
    timerfd_settime,
};
use tz::{DateTime, TimeZone, TimeZoneSettings};

use crate::files;

const MOST: usize = 1 << 20;
const MINUTE: u64 = 60;
pub struct Clock {
    zone: TimeZone,
    dates: Dates,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reads {
    pub time: Time,
    pub date: String,
}

impl Clock {
    pub fn local(named: Option<&str>, dates: Dates) -> Self {
        let settings = TimeZoneSettings::new(TimeZoneSettings::DEFAULT_DIRECTORIES, |path| {
            Ok(files::whole(Path::new(path), MOST)?)
        });
        let zone = match named {
            Some("") => Ok(TimeZone::utc()),
            Some(named) => settings.parse_posix_tz(named),
            None => settings.parse_local(),
        };
        Self {
            zone: zone.unwrap_or_else(|_| TimeZone::utc()),
            dates,
        }
    }

    pub fn reads(&self, now: SystemTime, faces: &Faces) -> Reads {
        let seconds = i64::try_from(since(now).as_secs()).unwrap_or_default();
        let told = DateTime::from_timespec(seconds, 0, self.zone.as_ref());
        let told = told.or_else(|_| DateTime::from_timespec(seconds, 0, TimeZone::utc().as_ref()));
        let Ok(told) = told else {
            return Reads::default();
        };
        let date = (told.year(), told.month(), told.month_day());
        Reads {
            time: self
                .dates
                .time(told.hour(), told.minute(), |text| faces.light.draws(text)),
            date: self
                .dates
                .date(date, told.week_day(), |text| faces.medium.draws(text)),
        }
    }
}

fn since(now: SystemTime) -> Duration {
    now.duration_since(UNIX_EPOCH).unwrap_or_default()
}

pub struct Minutes(OwnedFd);

impl AsFd for Minutes {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl Minutes {
    pub fn begin() -> Result<Self, String> {
        let flags = TimerfdFlags::CLOEXEC | TimerfdFlags::NONBLOCK;
        let minutes = Self(timerfd_create(TimerfdClockId::Realtime, flags).map_err(no_clock)?);
        minutes.wakes_at(the_next_minute(SystemTime::now()))?;
        Ok(minutes)
    }

    pub fn passes(&self) -> Result<(), String> {
        match rustix::io::read(&self.0, &mut [0; 8]) {
            Ok(_) | Err(Errno::CANCELED) => self.wakes_at(the_next_minute(SystemTime::now())),
            Err(Errno::AGAIN | Errno::INTR) => Ok(()),
            Err(error) => Err(no_clock(error)),
        }
    }

    fn wakes_at(&self, at: Duration) -> Result<(), String> {
        let never = Duration::ZERO
            .try_into()
            .map_err(|_| no_clock(Errno::RANGE))?;
        let at: Timespec = at.try_into().map_err(|_| no_clock(Errno::RANGE))?;
        let once = Itimerspec {
            it_interval: never,
            it_value: at,
        };
        let flags = TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET;
        timerfd_settime(&self.0, flags, &once)
            .map(drop)
            .map_err(no_clock)
    }
}

fn no_clock(error: Errno) -> String {
    format!("the minutes cannot be counted: {error}")
}

fn the_next_minute(now: SystemTime) -> Duration {
    Duration::from_secs((since(now).as_secs() / MINUTE + 1) * MINUTE)
}

#[cfg(test)]
mod tests {
    use rustix::event::{PollFd, PollFlags, poll};
    use rustix::time::timerfd_gettime;

    use super::*;

    const CHRISTMAS_EVE: u64 = 1_798_115_400;

    fn at(zone: Option<&str>, seconds: u64) -> (String, String) {
        let faces = Faces::built_in().unwrap();
        let clock = Clock::local(zone, Dates::default());
        let told = clock.reads(UNIX_EPOCH + Duration::from_secs(seconds), &faces);
        (told.time.digits, told.date)
    }

    fn reads(time: &str, date: &str) -> (String, String) {
        (time.to_string(), date.to_string())
    }

    #[test]
    fn it_reads_the_hour_and_the_day_of_the_zone() {
        let zones = [
            ("", "12:30", "Thursday, 24 December"),
            (
                "CET-1CEST,M3.5.0,M10.5.0/3",
                "13:30",
                "Thursday, 24 December",
            ),
            ("LINT-14", "02:30", "Friday, 25 December"),
            ("AoE12", "00:30", "Thursday, 24 December"),
        ];
        for (zone, time, date) in zones {
            assert_eq!(at(Some(zone), CHRISTMAS_EVE), reads(time, date), "{zone}");
        }
    }

    #[test]
    fn it_speaks_as_the_locale_does_where_the_font_can() {
        let faces = Faces::built_in().unwrap();
        let reads = |name: &'static str| {
            let dates = Dates::named(|asked| (asked == "LANG").then(|| name.into()));
            let now = UNIX_EPOCH + Duration::from_secs(CHRISTMAS_EVE);
            let told = Clock::local(Some("CET-1"), dates).reads(now, &faces);
            (told.time.digits, told.time.beside, told.date)
        };
        let told =
            |digits: &str, beside: &str, date: &str| (digits.into(), beside.into(), date.into());
        assert_eq!(
            reads("ru_RU.UTF-8"),
            told("13:30", "", "четверг, 24 декабря")
        );
        assert_eq!(
            reads("en_US.UTF-8"),
            told("1:30", "PM", "Thursday, December 24")
        );
        assert_eq!(
            reads("he_IL.UTF-8"),
            told("13:30", "", "יום חמישי, 24 בדצמבר")
        );
        assert_eq!(
            reads("ja_JP.UTF-8"),
            told("13:30", "", "Thursday, 24 December")
        );
    }

    #[test]
    fn the_file_of_a_zone_knows_when_its_summer_is() {
        let mut file = Vec::new();
        for _ in 0..2 {
            file.extend(b"TZif3");
            file.extend([0; 15]);
            for count in [0, 0, 0, 0, 1, 4_u32] {
                file.extend(count.to_be_bytes());
            }
            file.extend(7_200_i32.to_be_bytes());
            file.extend(b"\0\0IST\0");
        }
        file.extend(b"\nIST-2IDT,M3.4.4/26,M10.5.0\n");
        let path = std::env::temp_dir().join(format!("bach-lock-zone-{}", std::process::id()));
        std::fs::write(&path, file).unwrap();
        let days = [
            (0, reads("14:30", "Thursday, 24 December")),
            (180, reads("15:30", "Saturday, 27 June")),
            (273, reads("14:30", "Thursday, 26 March")),
            (272, reads("15:30", "Friday, 27 March")),
        ];
        for (before, told) in days {
            assert_eq!(at(path.to_str(), CHRISTMAS_EVE - before * 86_400), told);
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_zone_that_cannot_be_read_is_utc_and_no_wrong_file_holds_it_up() {
        for zone in ["Nowhere/Land", ":/dev/zero", ":/proc/self/fd", "\0"] {
            assert_eq!(at(Some(zone), CHRISTMAS_EVE).0, "12:30", "{zone}");
        }
        assert_eq!(at(Some(""), 0), reads("00:00", "Thursday, 1 January"));
        assert_eq!(
            Clock::local(Some(""), Dates::default())
                .reads(
                    UNIX_EPOCH - Duration::from_secs(5),
                    &Faces::built_in().unwrap()
                )
                .time
                .digits,
            "00:00"
        );
        assert!(!at(None, CHRISTMAS_EVE).0.is_empty());
        assert!(!at(Some("LINT-14"), u64::MAX / 4).0.contains('-'));
    }

    #[test]
    fn the_next_minute_begins_when_this_one_ends() {
        let at = |millis| the_next_minute(UNIX_EPOCH + Duration::from_millis(millis)).as_secs();
        assert_eq!([0, 59_999, 60_000, 90_500].map(at), [60, 60, 120, 120]);
    }

    #[test]
    fn it_wakes_when_the_time_has_come_and_then_waits_for_the_next_minute() {
        let minutes = Minutes::begin().unwrap();
        let wakes = |patience: i64| {
            let mut polled = [PollFd::new(&minutes, PollFlags::IN)];
            let patience = Timespec {
                tv_sec: 0,
                tv_nsec: patience * 1_000_000,
            };
            poll(&mut polled, Some(&patience)).unwrap() == 1
        };
        for _ in 0..2 {
            let now = since(SystemTime::now());
            minutes.wakes_at(now + Duration::from_millis(60)).unwrap();
            minutes.passes().unwrap();
            assert!(wakes(900));
            assert!(since(SystemTime::now()) >= now + Duration::from_millis(60));
            minutes.passes().unwrap();
            let left = timerfd_gettime(&minutes).unwrap().it_value;
            assert!(left.tv_sec < 60 && left.tv_sec + left.tv_nsec > 0);
        }
    }
}

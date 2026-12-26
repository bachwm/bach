use std::ffi::OsString;

use icu_calendar::{Date, Gregorian};
use icu_datetime::fieldsets::{MDE, T};
use icu_datetime::{FixedCalendarDateTimeFormatter, NoCalendarFormatter, input};
use icu_locale_core::Locale;

const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

type Days = FixedCalendarDateTimeFormatter<Gregorian, MDE>;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Time {
    pub digits: String,
    pub beside: String,
}

#[derive(Default)]
pub struct Dates {
    times: Option<NoCalendarFormatter<T>>,
    days: Option<Days>,
}

fn days(locale: Locale) -> Option<Days> {
    Days::try_new(locale.into(), MDE::long()).ok()
}

fn day(days: &Days, (year, month, day): (i32, u8, u8)) -> Option<String> {
    let date = Date::try_new_gregorian(year, month, day).ok()?;
    Some(days.format(&date).to_string())
}

fn split(written: &str) -> Option<Time> {
    let from = written.find(|letter: char| letter.is_ascii_digit())?;
    let until = written.rfind(|letter: char| letter.is_ascii_digit())? + 1;
    let beside = [written.get(..from)?, written.get(until..)?];
    Some(Time {
        digits: written.get(from..until)?.to_owned(),
        beside: beside.map(str::trim).concat(),
    })
}

impl Dates {
    pub fn named(given: impl Fn(&str) -> Option<OsString>) -> Self {
        let Some(locale) = crate::of("LC_TIME", given) else {
            return Self::default();
        };
        let sample = |locale| day(&days(locale)?, (2026, 12, 24));
        if sample(locale.clone()) == sample(Locale::UNKNOWN) {
            return Self::default();
        }
        Self {
            times: NoCalendarFormatter::try_new((&locale).into(), T::hm()).ok(),
            days: days(locale),
        }
    }

    pub fn time(&self, hour: u8, minute: u8, can_be_drawn: impl Fn(&str) -> bool) -> Time {
        let told = || {
            let time = input::Time::try_new(hour, minute, 0, 0).ok()?;
            let written = self.times.as_ref()?.format(&time).to_string();
            split(&written).filter(|_| can_be_drawn(&written))
        };
        told().unwrap_or_else(|| Time {
            digits: format!("{hour:02}:{minute:02}"),
            beside: String::new(),
        })
    }

    pub fn date(
        &self,
        date: (i32, u8, u8),
        weekday: u8,
        can_be_drawn: impl Fn(&str) -> bool,
    ) -> String {
        let told = self.days.as_ref().and_then(|days| day(days, date));
        told.filter(|told| can_be_drawn(told)).unwrap_or_else(|| {
            let (_, month, day) = date;
            let weekday = DAYS.get(usize::from(weekday)).copied();
            let month = MONTHS.get(usize::from(month).wrapping_sub(1)).copied();
            let [weekday, month] = [weekday, month].map(Option::unwrap_or_default);
            format!("{weekday}, {day} {month}")
        })
    }
}

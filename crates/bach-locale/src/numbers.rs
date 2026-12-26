use std::ffi::OsString;

use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Numbers {
    point: char,
}

impl Default for Numbers {
    fn default() -> Self {
        Self { point: '.' }
    }
}

impl Numbers {
    pub fn named(given: impl Fn(&str) -> Option<OsString>) -> Self {
        let point = || {
            let locale = crate::of("LC_NUMERIC", given)?;
            let numbers = DecimalFormatter::try_new(locale.into(), Default::default()).ok()?;
            let written = numbers.format(&"1.5".parse::<Decimal>().ok()?).to_string();
            written.strip_prefix('1')?.strip_suffix('5')?.parse().ok()
        };
        point().map_or_else(Self::default, |point| Self { point })
    }

    pub fn written(self, number: &str) -> String {
        number.replace('.', self.point.encode_utf8(&mut [0; 4]))
    }
}

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use crate::syntax::Node;
use crate::{Error, Errors, MAX_ERRORS, examine_as, one_word, version_first, whole, yes_no};

pub const MINUTES: RangeInclusive<u64> = 0..=1440;
pub const PERCENT: RangeInclusive<u64> = 0..=99;

pub const PROFILES: [(&str, Profile); 3] = [
    (Profile::PowerSaver.word(), Profile::PowerSaver),
    (Profile::Balanced.word(), Profile::Balanced),
    (Profile::Performance.word(), Profile::Performance),
];

const MANAGE: &str = "manage";
const PROFILE_ON_BATTERY: &str = "profile-on-battery";
const PROFILE_ON_THE_CHARGER: &str = "profile-on-charger";
const DIMS_TO: &str = "dim-on-battery-to";
const CHARGE_LIMIT: &str = "charge-limit";
const ON_BATTERY: &str = "sleep-on-battery-after-minutes";
const ON_THE_CHARGER: &str = "sleep-on-charger-after-minutes";
const LOW: &str = "battery-low";
const VERY_LOW: &str = "battery-very-low";
const SLEEPS_AT: &str = "sleep-at-battery";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    PowerSaver,
    #[default]
    Balanced,
    Performance,
}

impl Profile {
    pub const fn word(self) -> &'static str {
        match self {
            Profile::PowerSaver => "power-saver",
            Profile::Balanced => "balanced",
            Profile::Performance => "performance",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Power {
    pub manage: bool,
    pub profile_on_battery: Option<Profile>,
    pub profile_on_the_charger: Option<Profile>,
    pub dims_to: u64,
    pub charge_limit: Option<bool>,
    pub on_battery_after_minutes: u64,
    pub on_the_charger_after_minutes: u64,
    pub low: u64,
    pub very_low: u64,
    pub sleeps_at: u64,
}

impl Default for Power {
    fn default() -> Power {
        Power {
            manage: true,
            profile_on_battery: None,
            profile_on_the_charger: None,
            dims_to: 0,
            charge_limit: None,
            on_battery_after_minutes: 15,
            on_the_charger_after_minutes: 0,
            low: 15,
            very_low: 5,
            sleeps_at: 3,
        }
    }
}

impl Power {
    pub fn profile(&self, on_the_charger: bool) -> Option<Profile> {
        let (now, other) = if on_the_charger {
            (self.profile_on_the_charger, self.profile_on_battery)
        } else {
            (self.profile_on_battery, self.profile_on_the_charger)
        };
        now.or(other.map(|_| Profile::default()))
    }
}

pub fn read(bytes: &[u8]) -> Result<Power, Vec<Error>> {
    examine_as(bytes, power).0
}

fn power(nodes: &[Node], errors: &mut Errors<'_>) -> Power {
    let mut power = Power::default();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for node in version_first(nodes, errors) {
        if errors.count >= MAX_ERRORS {
            break;
        }
        let name = node.name.as_str();
        if let Some(first) = seen.get(name) {
            errors.again(node.at, *first, |earlier| {
                format!("`{name}` is given twice; the first time is on line {earlier}")
            });
            continue;
        }
        if name == MANAGE {
            seen.insert(name, node.at);
            power.manage = yes_no(node, errors).unwrap_or(power.manage);
            continue;
        }
        if name == CHARGE_LIMIT {
            seen.insert(name, node.at);
            power.charge_limit = yes_no(node, errors);
            continue;
        }
        let profile = match name {
            PROFILE_ON_BATTERY => Some(&mut power.profile_on_battery),
            PROFILE_ON_THE_CHARGER => Some(&mut power.profile_on_the_charger),
            _ => None,
        };
        if let Some(profile) = profile {
            seen.insert(name, node.at);
            *profile = one_word(node, &PROFILES, errors);
            continue;
        }
        let (slot, range, unit) = match name {
            DIMS_TO => (&mut power.dims_to, PERCENT, "percent"),
            ON_BATTERY => (&mut power.on_battery_after_minutes, MINUTES, "minutes"),
            ON_THE_CHARGER => (&mut power.on_the_charger_after_minutes, MINUTES, "minutes"),
            LOW => (&mut power.low, PERCENT, "percent"),
            VERY_LOW => (&mut power.very_low, PERCENT, "percent"),
            SLEEPS_AT => (&mut power.sleeps_at, PERCENT, "percent"),
            _ => {
                errors.add(
                    node.at,
                    format!(
                        "`power.kdl` knows no setting `{name}`; it holds `{MANAGE}`, `{PROFILE_ON_BATTERY}`, `{PROFILE_ON_THE_CHARGER}`, `{DIMS_TO}`, `{CHARGE_LIMIT}`, `{ON_BATTERY}`, `{ON_THE_CHARGER}`, `{LOW}`, `{VERY_LOW}` and `{SLEEPS_AT}`"
                    ),
                );
                continue;
            }
        };
        seen.insert(name, node.at);
        let expects = format!(
            "`{name}` takes one whole number of {unit} from 0 to {}, where 0 means never",
            range.end()
        );
        if let Some(number) = whole(node, &range, &expects, errors) {
            *slot = number;
        }
    }
    power
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(text: &str) -> Vec<String> {
        let read = read(format!("version 1\n{text}\n").as_bytes());
        read.unwrap_err().iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_file_with_nothing_but_its_version_keeps_what_is_built_in() {
        assert_eq!(read(b"version 1\n"), Ok(Power::default()));
        assert!(read(b"").is_err());
    }

    #[test]
    fn every_setting_is_read() {
        let file = "version 1\nmanage no\nprofile-on-battery power-saver\nprofile-on-charger performance\ndim-on-battery-to 70\ncharge-limit yes\nsleep-on-battery-after-minutes 20\nsleep-on-charger-after-minutes 90\nbattery-low 30\nbattery-very-low 10\nsleep-at-battery 0\n";
        let wanted = Power {
            manage: false,
            profile_on_battery: Some(Profile::PowerSaver),
            profile_on_the_charger: Some(Profile::Performance),
            dims_to: 70,
            charge_limit: Some(true),
            on_battery_after_minutes: 20,
            on_the_charger_after_minutes: 90,
            low: 30,
            very_low: 10,
            sleeps_at: 0,
        };
        assert_eq!(read(file.as_bytes()), Ok(wanted));
    }

    #[test]
    fn a_profile_that_is_not_written_is_balanced_once_the_other_one_is() {
        let (saver, balanced) = (Some(Profile::PowerSaver), Some(Profile::Balanced));
        for (text, on_battery, on_the_charger) in [
            ("", None, None),
            ("profile-on-battery power-saver", saver, balanced),
            ("profile-on-charger power-saver", balanced, saver),
        ] {
            let power = read(format!("version 1\n{text}\n").as_bytes()).unwrap();
            assert_eq!(power.profile(false), on_battery, "{text}");
            assert_eq!(power.profile(true), on_the_charger, "{text}");
        }
    }

    #[test]
    fn what_cannot_be_used_is_said_with_its_place() {
        assert_eq!(
            refused("sleep-on-battery-after-minutes 1441"),
            [
                "2:32: `sleep-on-battery-after-minutes` takes one whole number of minutes from 0 to 1440, where 0 means never"
            ]
        );
        assert_eq!(
            refused("battery-low 100"),
            [
                "2:13: `battery-low` takes one whole number of percent from 0 to 99, where 0 means never"
            ]
        );
        assert_eq!(
            refused("battery-low 10\nbattery-low 10"),
            ["3:1: `battery-low` is given twice; the first time is on line 2"]
        );
        assert_eq!(
            refused("manage never\nmanage no"),
            [
                "2:8: `manage` takes one of the words `yes` and `no`, without quotes",
                "3:1: `manage` is given twice; the first time is on line 2"
            ]
        );
        assert_eq!(
            refused("profile-on-battery fast"),
            [
                "2:20: `profile-on-battery` takes one of the words `power-saver`, `balanced` and `performance`, without quotes"
            ]
        );
        assert_eq!(
            refused("hibernate yes"),
            [
                "2:1: `power.kdl` knows no setting `hibernate`; it holds `manage`, `profile-on-battery`, `profile-on-charger`, `dim-on-battery-to`, `charge-limit`, `sleep-on-battery-after-minutes`, `sleep-on-charger-after-minutes`, `battery-low`, `battery-very-low` and `sleep-at-battery`"
            ]
        );
    }
}

use std::path::{Path, PathBuf};

pub const FOLDER: &str = "/sys/class/power_supply";
pub(crate) const MOST: usize = 64;
const MOST_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub charger: bool,
    pub falling: bool,
    pub percent: Option<u8>,
}

impl Default for Reading {
    fn default() -> Reading {
        Reading {
            charger: true,
            falling: false,
            percent: None,
        }
    }
}

struct Battery {
    falling: bool,
    microwatts: Option<u64>,
    percent: Option<u64>,
    energy: Option<(u64, u64)>,
    charge: Option<(u64, u64)>,
}

impl Battery {
    fn share(&self) -> Option<u64> {
        let told = self.percent.map(|percent| percent.min(100));
        told.or_else(|| share(self.energy.or(self.charge)?))
    }
}

pub(crate) fn word(supply: &Path, name: &str) -> Option<String> {
    let bytes = bach_file::whole(&supply.join(name), MOST_BYTES).ok()?;
    Some(String::from_utf8(bytes).ok()?.trim().to_string())
}

pub(crate) fn number(supply: &Path, name: &str) -> Option<u64> {
    word(supply, name)?.parse().ok()
}

fn pair(supply: &Path, what: &str) -> Option<(u64, u64)> {
    let now = number(supply, &format!("{what}_now"))?;
    let full = number(supply, &format!("{what}_full")).filter(|full| *full > 0)?;
    Some((now, full))
}

fn microwatts(supply: &Path) -> Option<u64> {
    number(supply, "power_now").or_else(|| {
        let (amps, volts) = (
            number(supply, "current_now")?,
            number(supply, "voltage_now")?,
        );
        Some(amps.checked_mul(volts)? / 1_000_000)
    })
}

fn battery(supply: &Path) -> Option<Battery> {
    (word(supply, "present").as_deref() != Some("0")).then(|| Battery {
        falling: word(supply, "status").as_deref() == Some("Discharging"),
        microwatts: microwatts(supply),
        percent: number(supply, "capacity"),
        energy: pair(supply, "energy"),
        charge: pair(supply, "charge"),
    })
}

fn share((now, full): (u64, u64)) -> Option<u64> {
    let share = (u128::from(now) * 100).checked_div(u128::from(full))?;
    u64::try_from(share.min(100)).ok()
}

fn summed(batteries: &[Battery], of: impl Fn(&Battery) -> Option<(u64, u64)>) -> Option<u64> {
    let pairs: Option<Vec<(u64, u64)>> = batteries.iter().map(of).collect();
    let whole = pairs?
        .into_iter()
        .fold((0_u64, 0_u64), |(now, full), pair| {
            (now.saturating_add(pair.0), full.saturating_add(pair.1))
        });
    share(whole)
}

fn averaged(batteries: &[Battery]) -> Option<u64> {
    let known: Vec<u64> = batteries.iter().filter_map(Battery::share).collect();
    known
        .iter()
        .sum::<u64>()
        .checked_div(u64::try_from(known.len()).ok()?)
}

fn percent(batteries: &[Battery]) -> Option<u8> {
    let percent = match batteries {
        [only] => only.share(),
        several => summed(several, |battery| battery.energy)
            .or_else(|| summed(several, |battery| battery.charge))
            .or_else(|| averaged(several)),
    };
    percent.and_then(|percent| u8::try_from(percent).ok())
}

fn supplies(folder: &Path) -> (Vec<Battery>, bool) {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let supplies: Vec<PathBuf> = entries
        .take(MOST)
        .map(|entry| entry.path())
        .filter(|supply| word(supply, "scope").as_deref() != Some("Device"))
        .collect();
    let mut batteries = Vec::new();
    let mut plugged = false;
    for supply in &supplies {
        match word(supply, "type").as_deref() {
            Some("Battery") => batteries.extend(battery(supply)),
            Some(_) => plugged |= number(supply, "online").is_some_and(|online| online > 0),
            None => {}
        }
    }
    (batteries, plugged)
}

pub fn watts(folder: &Path) -> Option<u64> {
    let (batteries, _) = supplies(folder);
    let falling = batteries.iter().filter(|battery| battery.falling);
    let microwatts: Vec<u64> = falling.filter_map(|battery| battery.microwatts).collect();
    let all = microwatts.iter().sum::<u64>();
    (all > 0).then_some((all + 500_000) / 1_000_000)
}

pub fn read(folder: &Path) -> Reading {
    let (batteries, plugged) = supplies(folder);
    let falling = batteries.iter().any(|battery| battery.falling);
    Reading {
        charger: plugged || !falling,
        falling,
        percent: percent(&batteries),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    static FOLDERS: AtomicU32 = AtomicU32::new(0);

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            let number = FOLDERS.fetch_add(1, Ordering::Relaxed);
            let name = format!("bach-power-{}-{number}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn put(&self, name: &str, text: &str) {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const BATTERY: [(&str, &str); 3] = [
        ("type", "Battery"),
        ("present", "1"),
        ("status", "Discharging"),
    ];
    const PULLED: [(&str, &str); 2] = [("type", "Mains"), ("online", "0")];
    const PLUGGED: [(&str, &str); 2] = [("type", "Mains"), ("online", "1")];

    fn seen(supplies: &[(&str, &[(&str, &str)])]) -> Reading {
        let folder = Folder::new();
        for (supply, words) in supplies {
            for (name, word) in *words {
                folder.put(&format!("{supply}/{name}"), &format!("{word}\n"));
            }
        }
        read(folder.path())
    }

    fn with(percent: u64, status: &str) -> Vec<(String, String)> {
        [
            ("type", "Battery"),
            ("present", "1"),
            ("status", status),
            ("capacity", &percent.to_string()),
        ]
        .map(|(name, word)| (name.to_string(), word.to_string()))
        .to_vec()
    }

    fn refs(words: &[(String, String)]) -> Vec<(&str, &str)> {
        let words = words.iter();
        words.map(|(name, word)| (&**name, &**word)).collect()
    }

    #[test]
    fn a_machine_without_a_battery_counts_as_plugged_in() {
        assert_eq!(seen(&[]), Reading::default());
        assert_eq!(seen(&[("AC", &PULLED)]), Reading::default());
        assert_eq!(read(Path::new("/nowhere/at/all")), Reading::default());
    }

    #[test]
    fn the_charger_and_the_battery_are_told_apart() {
        let falls = with(42, "Discharging");
        let charges = with(42, "Charging");
        let on = |charger, falling| Reading {
            charger,
            falling,
            percent: Some(42),
        };
        assert_eq!(
            seen(&[("AC", &PULLED), ("BAT0", &refs(&falls))]),
            on(false, true)
        );
        assert_eq!(
            seen(&[("AC", &PLUGGED), ("BAT0", &refs(&charges))]),
            on(true, false)
        );
        assert_eq!(seen(&[("BAT0", &refs(&charges))]), on(true, false));
        assert_eq!(
            seen(&[("AC", &PLUGGED), ("BAT0", &refs(&falls))]),
            on(true, true),
            "a charger that is too weak"
        );
    }

    #[test]
    fn the_battery_of_a_mouse_is_not_the_laptops() {
        let empty = with(2, "Discharging");
        let mouse = [&refs(&empty)[..], &[("scope", "Device")]].concat();
        assert_eq!(seen(&[("hid-mouse", &mouse)]), Reading::default());
    }

    #[test]
    fn what_the_computer_draws_is_what_all_falling_batteries_give() {
        let folder = Folder::new();
        let gives = |supply: &str, words: &[(&str, &str)]| {
            for (name, word) in BATTERY.iter().chain(words) {
                folder.put(&format!("{supply}/{name}"), word);
            }
            watts(folder.path())
        };
        assert_eq!(gives("BAT0", &[]), None);
        assert_eq!(gives("BAT0", &[("power_now", "4600000")]), Some(5));
        let other = [("current_now", "400000"), ("voltage_now", "11000000")];
        assert_eq!(gives("BAT1", &other), Some(9));
        assert_eq!(gives("BAT1", &[("status", "Charging")]), Some(5));
    }

    #[test]
    fn several_batteries_count_together_by_what_they_hold() {
        let holds = |what: &'static str, now: &'static str, full: &'static str| {
            let words = [("capacity", "50"), (what, now)];
            [&BATTERY[..], &words, &[(full_of(what), full)]].concat()
        };
        fn full_of(what: &str) -> &'static str {
            if what == "energy_now" {
                "energy_full"
            } else {
                "charge_full"
            }
        }
        let small = holds("energy_now", "0", "20000000");
        let big = holds("energy_now", "30000000", "80000000");
        assert_eq!(seen(&[("BAT0", &small), ("BAT1", &big)]).percent, Some(30));
        let small = holds("charge_now", "1000", "2000");
        let big = holds("charge_now", "1000", "8000");
        assert_eq!(seen(&[("BAT0", &small), ("BAT1", &big)]).percent, Some(20));
        let bare = |percent| with(percent, "Discharging");
        assert_eq!(
            seen(&[("BAT0", &refs(&bare(10))), ("BAT1", &refs(&bare(30)))]).percent,
            Some(20)
        );
    }

    #[test]
    fn batteries_that_measure_in_different_units_still_count() {
        let measures = |now, full| {
            let words = [(now, "200"), (full, "10000")];
            [&BATTERY[..], &words].concat()
        };
        let energy = measures("energy_now", "energy_full");
        let charge = measures("charge_now", "charge_full");
        let nothing = BATTERY.to_vec();
        let both = [("BAT0", &energy[..]), ("BAT1", &charge)];
        assert_eq!(seen(&both).percent, Some(2));
        assert_eq!(seen(&both[..1]).percent, Some(2));
        let one_is_silent = [("BAT0", &energy[..]), ("BAT1", &nothing)];
        assert_eq!(seen(&one_is_silent).percent, Some(2));
    }

    #[test]
    fn a_battery_that_is_not_there_or_says_nonsense_warns_nobody() {
        let taken_out = [("type", "Battery"), ("present", "0"), ("capacity", "0")];
        assert_eq!(seen(&[("BAT1", &taken_out)]), Reading::default());
        let nonsense = [&BATTERY[..], &[("capacity", "-1")]].concat();
        assert_eq!(seen(&[("BAT0", &nonsense)]).percent, None);
        let empty = [&BATTERY[..], &[("energy_now", "0"), ("energy_full", "0")]].concat();
        assert_eq!(seen(&[("BAT0", &empty)]).percent, None);
        let huge = [("energy_now", "184467440737095517"), ("energy_full", "1")];
        let huge = [&BATTERY[..], &huge].concat();
        let low = [&BATTERY[..], &[("capacity", "2")]].concat();
        assert_eq!(
            seen(&[("BAT0", &huge), ("BAT1", &low)]).percent,
            Some(51),
            "a full one and an empty one"
        );
    }
}

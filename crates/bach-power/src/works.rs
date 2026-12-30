use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use bach_config::power::Profile;

use crate::backlight;
use crate::buses::{Buses, Inhibitor};
use crate::supplies::{self, word};

pub const CLASSES: &str = "/sys/class";
pub const PROCESSES: &str = "/proc";
const MOST: usize = 1024;
const MOST_BYTES: usize = 4096;
const LID: u64 = 1;
const BACH: &str = "Bach";
const BLOCKS: &str = "block";

fn covers(whats: &str, what: &str) -> bool {
    whats.split(':').any(|one| one == what)
}

fn sleeps(can: &str, held: &[Inhibitor]) -> &'static str {
    let held_off = (held.iter())
        .any(|(what, _, _, mode, ..)| mode.starts_with(BLOCKS) && covers(what, "sleep"));
    match can {
        "yes" | "inhibited" | "inhibitor-blocked" => "yes",
        "challenge" if held_off => "yes",
        "challenge" | "challenge-inhibitor-blocked" => "no password",
        "na" => "no unsupported",
        _ => "no forbidden",
    }
}

fn decides(what: &str, held: Option<&[Inhibitor]>, uid: u32) -> &'static str {
    let is_ours = |(whats, who, _, mode, of, _): &Inhibitor| {
        who == BACH && *of == uid && mode == BLOCKS && covers(whats, what)
    };
    match held.map(|held| held.iter().any(is_ours)) {
        Some(true) => "bach",
        Some(false) => "system",
        None => "unknown",
    }
}

fn is_a_lid(input: &Path) -> bool {
    let switches = word(input, "capabilities/sw");
    let last = switches
        .as_deref()
        .and_then(|words| words.split(' ').next_back());
    last.and_then(|last| u64::from_str_radix(last, 16).ok())
        .is_some_and(|switches| switches & LID != 0)
}

fn has_a_lid(inputs: &Path) -> bool {
    let inputs = std::fs::read_dir(inputs).into_iter().flatten().flatten();
    inputs.take(MOST).any(|input| is_a_lid(&input.path()))
}

fn is_the_program(process: &Path) -> bool {
    let line = bach_file::whole(&process.join("cmdline"), MOST_BYTES).unwrap_or_default();
    let alone = line.strip_suffix(&[0]).filter(|word| !word.contains(&0));
    let program = alone.map(|word| Path::new(OsStr::from_bytes(word)));
    program.and_then(Path::file_name) == Some("bach-power".as_ref())
}

fn runs(processes: &Path, uid: u32) -> bool {
    let processes = std::fs::read_dir(processes).into_iter().flatten().flatten();
    processes
        .filter(|process| process.metadata().is_ok_and(|about| about.uid() == uid))
        .any(|process| is_the_program(&process.path()))
}

pub fn told(classes: &Path, processes: &Path, buses: &Buses, uid: u32) -> String {
    let asked = buses.asks_about_sleep().ok();
    let held = asked.as_ref().map(|(_, held)| held.as_slice());
    let sleep = (asked.as_ref()).map_or("no logind", |(can, held)| sleeps(can, held));
    let supplies = classes.join("power_supply");
    let reading = supplies::read(&supplies);
    let or_none = |number: Option<u64>| number.map_or("none".to_string(), |is| is.to_string());
    let battery = or_none(reading.percent.map(u64::from));
    let watts = or_none(supplies::watts(&supplies));
    let yes_no = |is: bool| if is { "yes" } else { "no" };
    let charger = yes_no(reading.charger);
    let profiles = buses.profiles();
    let profile = profiles.now.map_or("none", Profile::word);
    let offers: Vec<&str> = profiles.offers.into_iter().map(Profile::word).collect();
    let offers = if offers.is_empty() {
        "none".to_string()
    } else {
        offers.join(" ")
    };
    let backlight = match backlight::is_there(&classes.join("backlight")) {
        true => "yes",
        false => "none",
    };
    let (limit, limit_at) = match buses.limit() {
        Ok(Some(limit)) => (if limit.on { "on" } else { "off" }, limit.at),
        Ok(None) => ("none", None),
        Err(_) => ("no upower", None),
    };
    let limit_at = or_none(limit_at.map(u64::from));
    let lid = if has_a_lid(&classes.join("input")) {
        decides("handle-lid-switch", held, uid)
    } else {
        "none"
    };
    let button = decides("handle-power-key", held, uid);
    let runs = yes_no(runs(processes, uid));
    format!(
        "sleep {sleep}\nbattery {battery}\ncharger {charger}\nwatts {watts}\nprofile {profile}\nprofiles {offers}\nbacklight {backlight}\nlimit {limit}\nlimit-at {limit_at}\nlid {lid}\nbutton {button}\nruns {runs}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: u32 = 1000;

    fn held(what: &str, who: &str, mode: &str, uid: u32) -> Inhibitor {
        let word = str::to_string;
        (word(what), word(who), word("why"), word(mode), uid, 42)
    }

    #[test]
    fn a_program_that_holds_the_sleep_off_for_a_while_does_not_make_it_impossible() {
        let nobody = [held("sleep", "Bach", "delay", ME)];
        for (can, says) in [
            ("yes", "yes"),
            ("inhibited", "yes"),
            ("inhibitor-blocked", "yes"),
            ("challenge", "no password"),
            ("challenge-inhibitor-blocked", "no password"),
            ("na", "no unsupported"),
            ("no", "no forbidden"),
        ] {
            assert_eq!(sleeps(can, &nobody), says);
        }
        for mode in ["block", "block-weak"] {
            let pacman = [held("shutdown:sleep", "pacman", mode, 0)];
            assert_eq!(sleeps("challenge", &pacman), "yes");
            assert_eq!(sleeps("na", &pacman), "no unsupported");
        }
    }

    #[test]
    fn only_a_lock_of_the_person_s_own_bach_counts() {
        let what = "handle-power-key";
        for (whats, who, mode, uid, decides_it) in [
            (what, "Bach", "block", ME, "bach"),
            ("sleep:handle-power-key", "Bach", "block", ME, "bach"),
            ("handle-lid-switch", "Bach", "block", ME, "system"),
            (what, "gnome", "block", ME, "system"),
            (what, "Bach", "delay", ME, "system"),
            (what, "Bach", "block", ME + 1, "system"),
        ] {
            let held = [held(whats, who, mode, uid)];
            assert_eq!(decides(what, Some(&held), ME), decides_it, "{held:?}");
        }
        assert_eq!(decides(what, Some(&[]), ME), "system");
        assert_eq!(decides(what, None, ME), "unknown");
    }
}

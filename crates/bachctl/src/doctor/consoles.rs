use std::collections::{BTreeMap, BTreeSet};

use super::Finding;
use super::commands::asks_nothing;
use super::console_keys::{ConsoleKeys, Lead};
use super::machine::Machine;
use super::pam::login_counts_wrong_passwords;
use super::sysrq::{END_A_CONSOLE, once_bach_ends};
use super::units::Unit;

const LAST: u32 = 12;
const UNLESS_ITS_OWN: &str = ", unless that is the console of Bach itself, which is not known";
const NO_KEY_IS_KNOWN: &str = "whether a key leads there is not known";
const BESIDE_ANOTHER: &str = "another program runs there now, and beside that one systemd starts it only on the console that ReserveVT names in logind.conf, which it does not tell";

pub fn units() -> impl Iterator<Item = String> {
    let of_one = |number| ["autovt", "getty"].map(|kind| format!("{kind}@tty{number}.service"));
    (1..=LAST).flat_map(of_one)
}

#[derive(Clone)]
struct Console<'a> {
    id: &'a str,
    runs: bool,
    asks_nothing: Result<bool, String>,
}

type There<'a> = Result<Option<Console<'a>>, String>;

fn there<'a>(machine: &Machine, unit: &'a Unit) -> There<'a> {
    if !unit.is_there()? {
        return Ok(None);
    }
    let started = unit.starts(machine);
    Ok(Some(Console {
        id: unit.id()?,
        runs: unit.runs()?,
        asks_nothing: started.and_then(|started| asks_nothing(&started)),
    }))
}

fn both<'a>(machine: &Machine, units: &'a [Unit]) -> Vec<There<'a>> {
    let mut both: Vec<There> = Vec::new();
    for unit in units {
        let is_the_same =
            |known: &&There<'a>| matches!(known, Ok(Some(console)) if unit.id() == Ok(console.id));
        let known = both.iter().find(is_the_same).cloned();
        both.push(known.unwrap_or_else(|| there(machine, unit)));
    }
    both
}

enum Reached {
    Now,
    Perhaps(String),
    Never,
}

struct OnDemand(Result<u32, String>);

impl OnDemand {
    fn on(machine: &Machine) -> OnDemand {
        let told = machine.asks("loginctl", &["show-session", "--property=NAutoVTs"]);
        OnDemand(told.and_then(|told| {
            let number = told.trim().strip_prefix("NAutoVTs=");
            let number = number.and_then(|number| number.parse().ok());
            number.ok_or_else(|| "`loginctl show-session` did not say it".to_string())
        }))
    }

    fn reaches(&self, number: u32) -> Reached {
        let why = match &self.0 {
            Ok(last) if number <= *last => return Reached::Now,
            Ok(last) => format!(
                "NAutoVTs is {last}, and systemd does not tell ReserveVT; both stand in logind.conf"
            ),
            Err(why) => why.clone(),
        };
        Reached::Perhaps(format!(
            "nothing runs there now, and whether systemd starts it when somebody goes there is not known: {why}"
        ))
    }
}

fn called(numbers: &BTreeSet<u32>) -> String {
    let several: Vec<String> = numbers.iter().map(u32::to_string).collect();
    match several.as_slice() {
        [one] => format!("text console {one}"),
        several => format!("the text consoles {}", several.join(", ")),
    }
}

fn verb(numbers: &BTreeSet<u32>, one: &str) -> String {
    let ending = if numbers.len() == 1 { "s" } else { "" };
    format!("{one}{ending}")
}

fn fix(id: &str) -> String {
    format!(
        "`systemctl cat {id}` shows what starts there; take out what skips the password, such as `--autologin` or `-a`"
    )
}

fn from_which_bach_starts(machine: &Machine, number: u32, id: &str) -> Finding {
    let why = format!(
        "text console {number}, from which Bach starts, logs somebody in without a password, so whoever switches the computer off and on is past the lock, and whoever sits at the locked screen"
    );
    once_bach_ends(machine, &why, Some(END_A_CONSOLE)).fixed_by(fix(id))
}

fn unless(own: Option<u32>) -> &'static str {
    match own {
        Some(_) => "",
        None => UNLESS_ITS_OWN,
    }
}

type Open<'a> = BTreeMap<u32, &'a str>;

fn open_now(open: &Open, own: Option<u32>, keys: &ConsoleKeys) -> Option<Finding> {
    let (first, id) = open.first_key_value()?;
    let numbers = open.keys().copied().collect();
    let lets_in = format!(
        "{} {} somebody in without a password",
        called(&numbers),
        verb(&numbers, "log")
    );
    let finding = match keys.lead_to(*first) {
        Lead::There(pressed) => Finding::problem(format!(
            "{lets_in}, so whoever presses {pressed} at the locked screen is past the lock{}",
            unless(own)
        )),
        Lead::Nowhere => Finding::warning(format!(
            "{lets_in}, so whoever switches the computer off and on is past the lock"
        )),
        Lead::NotKnown => Finding::warning(format!(
            "{lets_in}, so whoever switches the computer off and on is past the lock, and perhaps whoever sits at the locked screen{}",
            unless(own)
        )),
    };
    Some(finding.fixed_by(fix(id)))
}

#[derive(Default)]
struct Asks {
    surely: Option<u32>,
    perhaps: Option<(u32, String)>,
}

fn guesses(
    asks: Asks,
    own: Option<u32>,
    keys: &ConsoleKeys,
    why: Option<String>,
) -> Option<Finding> {
    let Asks { surely, perhaps } = asks;
    if surely.is_none() && perhaps.is_none() {
        return None;
    }
    if let Some(why) = why {
        return Some(Finding::not_checked(format!(
            "whether the text consoles count wrong passwords: {why}"
        )));
    }
    let not_known = |number: u32, why: &str| {
        Some(Finding::not_checked(format!(
            "whether somebody at the locked screen can go on guessing your password at text console {number}, where nothing counts wrong ones: {why}"
        )))
    };
    let Some(first) = surely else {
        let (number, why) = perhaps?;
        return not_known(number, &why);
    };
    let pressed = match keys.lead_to(first) {
        Lead::There(pressed) => pressed,
        Lead::Nowhere => return None,
        Lead::NotKnown => return not_known(first, NO_KEY_IS_KNOWN),
    };
    let finding = Finding::warning(format!(
        "nothing counts wrong passwords at the text consoles, so whoever presses {pressed} at the locked screen can go on guessing yours there{}",
        unless(own)
    ));
    Some(finding.fixed_by(match keys.work_by_themselves() {
        true => "set up `pam_faillock` for `login`, or write `console-keys no` into the `lock` block of config.kdl: then only a login over the network can rescue a lock that does not work",
        false => "set up `pam_faillock` for `login`",
    }))
}

fn open_perhaps(open: &Open, why: &str) -> Option<Finding> {
    let (_, id) = open.first_key_value()?;
    let finding = Finding::warning(format!(
        "what systemd keeps ready for {} would log somebody in without a password; {why}",
        called(&open.keys().copied().collect())
    ));
    Some(finding.fixed_by(fix(id)))
}

fn not_known(numbers: &BTreeSet<u32>, why: &str) -> Finding {
    Finding::not_checked(format!(
        "whether {} {} somebody in without a password: {why}",
        called(numbers),
        verb(numbers, "let")
    ))
}

pub fn beside_the_lock(machine: &Machine, units: &[Unit], keys: &ConsoleKeys) -> Vec<Finding> {
    let own = machine.console_of_bach();
    let counts = keys
        .may_lead_somewhere()
        .then(|| login_counts_wrong_passwords(machine))
        .filter(|counts| *counts != Ok(true));
    let mut asks = Asks::default();
    let mut on_demand = None;
    let mut of_bach = None;
    let mut now = Open::new();
    let mut perhaps: BTreeMap<String, Open> = BTreeMap::new();
    let mut unknown: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for (number, both) in (1..).zip(units.chunks(2)) {
        let is_own = own == Some(number);
        let both = self::both(machine, both);
        let is_in_use = both.iter().flatten().flatten().any(|one| one.runs);
        for (console, starts_on_demand) in both.into_iter().zip([true, false]) {
            let console = match console {
                Ok(Some(console)) if console.asks_nothing != Ok(false) || counts.is_some() => {
                    console
                }
                Ok(_) => continue,
                Err(why) => {
                    unknown.entry(why).or_default().insert(number);
                    continue;
                }
            };
            let reached = if console.runs {
                Reached::Now
            } else if is_own || !starts_on_demand {
                Reached::Never
            } else if is_in_use {
                Reached::Perhaps(BESIDE_ANOTHER.to_string())
            } else {
                let on_demand = on_demand.get_or_insert_with(|| OnDemand::on(machine));
                on_demand.reaches(number)
            };
            match (reached, console.asks_nothing) {
                (Reached::Never, _) => {}
                (_, Err(why)) => {
                    unknown.entry(why).or_default().insert(number);
                }
                (Reached::Now, Ok(false)) if is_own => {}
                (Reached::Now, Ok(false)) => {
                    asks.surely.get_or_insert(number);
                }
                (Reached::Perhaps(why), Ok(false)) => {
                    asks.perhaps.get_or_insert((number, why));
                }
                (Reached::Now, Ok(true)) if is_own => {
                    of_bach = Some(from_which_bach_starts(machine, number, console.id));
                }
                (Reached::Now, Ok(true)) => {
                    now.entry(number).or_insert(console.id);
                }
                (Reached::Perhaps(why), Ok(true)) => {
                    let open = perhaps.entry(why).or_default();
                    open.entry(number).or_insert(console.id);
                }
            }
        }
    }
    let perhaps = perhaps
        .iter()
        .filter_map(|(why, open)| open_perhaps(open, why));
    let unknown = unknown.iter().map(|(why, numbers)| not_known(numbers, why));
    let open = open_now(&now, own, keys).into_iter().chain(of_bach);
    let guesses = counts.and_then(|counts| guesses(asks, own, keys, counts.err()));
    open.chain(perhaps).chain(unknown).chain(guesses).collect()
}

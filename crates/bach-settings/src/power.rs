use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bach_config::{value_in, with_value, wm};
use bach_file::{Reader, edits, understood};

use crate::page::{Act, Row};
use crate::words::{self, Speech};

const PROGRAM: &str = "bach-power";
const ASKS_EVERY: Duration = Duration::from_secs(5);
const ASKS_AGAIN: Duration = Duration::from_secs(2);
const ANSWERS_SOON: Duration = Duration::from_millis(50);
const NOT_THERE: &str = "runs no";
const NO_HOME: &str = "neither XDG_CONFIG_HOME nor HOME is set to a full path";
const NO_LOGIN: &str = "without a wm.kdl of yours, bach-power runs only until you log out";

pub const POWER: &str = "power.kdl";
const BACH: &str = "config.kdl";

const FILES: [(&str, Reader<()>); 2] = [
    (POWER, |bytes| bach_config::power::read(bytes).map(drop)),
    (BACH, |bytes| bach_config::read(bytes).map(drop)),
];

type Works = BTreeMap<String, String>;

#[derive(Debug, PartialEq, Eq)]
pub struct Setting {
    pub name: &'static str,
    pub file: &'static str,
    pub usual: &'static str,
    pub offers: &'static [&'static str],
}

impl Setting {
    pub fn called(&self) -> String {
        let cases = ["-on-battery", ON_CHARGER, "-with-monitors"];
        let name = self.name.to_owned();
        cases.iter().fold(name, |name, case| name.replace(case, ""))
    }

    pub fn does(&self) -> &'static str {
        match self.name {
            "battery-low" => "goes-away",
            "battery-very-low" => "stays-there",
            "sleep-at-battery" => "also-in-use",
            "power-button" => "held-a-second",
            "dim-on-battery-to" => "until-the-charger",
            "charge-limit" => "ages-slower",
            "lid-closed-with-monitors" => "beside-another-screen",
            _ if self.offers == PROFILES => "how-fast",
            _ if self.offers == LID => "no-other-screen",
            _ => "when-unused",
        }
    }
}

const fn one(
    name: &'static str,
    file: &'static str,
    usual: &'static str,
    offers: &'static [&'static str],
) -> Setting {
    Setting {
        name,
        file,
        usual,
        offers,
    }
}

const SLEEPS_AFTER: &[&str] = &["5", "10", "15", "30", "60", "0"];
const DARK_AFTER: &[&str] = &["2", "5", "10", "15", "30", "0"];
const LID: &[&str] = &["sleep", "stay-awake"];
const ON_CHARGER: &str = "-on-charger";
const PROFILES: &[&str] = &["power-saver", "balanced", "performance"];

pub static MANAGE: Setting = one("manage", POWER, "yes", &["yes", "no"]);
static PROFILE_ON_BATTERY: Setting = one("profile-on-battery", POWER, "", PROFILES);
static PROFILE_ON_THE_CHARGER: Setting = one("profile-on-charger", POWER, "", PROFILES);
pub static ON_BATTERY: Setting = one("sleep-on-battery-after-minutes", POWER, "15", SLEEPS_AFTER);
pub static ON_THE_CHARGER: Setting =
    one("sleep-on-charger-after-minutes", POWER, "0", SLEEPS_AFTER);
static LOW: Setting = one("battery-low", POWER, "15", &["10", "15", "20", "30", "0"]);
static VERY_LOW: Setting = one("battery-very-low", POWER, "5", &["3", "5", "8", "10", "0"]);
static NEARLY_EMPTY: Setting = one("sleep-at-battery", POWER, "3", &["2", "3", "5", "8", "0"]);
static DIMS_TO: Setting = one(
    "dim-on-battery-to",
    POWER,
    "0",
    &["80", "70", "50", "30", "0"],
);
static CHARGE_LIMIT: Setting = one("charge-limit", POWER, "", &["yes", "no"]);
static SCREENS_OFF_ON_BATTERY: Setting =
    one("screens-off-on-battery-after-minutes", BACH, "", DARK_AFTER);
static SCREENS_OFF: Setting = one("screens-off-after-minutes", BACH, "10", DARK_AFTER);
pub static BUTTON: Setting = one(
    "power-button",
    BACH,
    "ask",
    &["ask", "sleep", "screens-off", "shut-down", "nothing"],
);
static LID_ON_BATTERY: Setting = one("lid-closed-on-battery", BACH, "sleep", LID);
static LID_ON_THE_CHARGER: Setting = one("lid-closed-on-charger", BACH, "sleep", LID);
static LID_WITH_MONITORS: Setting = one("lid-closed-with-monitors", BACH, "stay-awake", LID);

pub static PAIRS: [[&Setting; 2]; 4] = [
    [&PROFILE_ON_BATTERY, &PROFILE_ON_THE_CHARGER],
    [&ON_BATTERY, &ON_THE_CHARGER],
    [&SCREENS_OFF_ON_BATTERY, &SCREENS_OFF],
    [&LID_ON_BATTERY, &LID_ON_THE_CHARGER],
];
pub static ONES: [&Setting; 7] = [
    &LOW,
    &VERY_LOW,
    &NEARLY_EMPTY,
    &CHARGE_LIMIT,
    &DIMS_TO,
    &LID_WITH_MONITORS,
    &BUTTON,
];

pub fn all() -> impl Iterator<Item = &'static Setting> {
    PAIRS.iter().flatten().chain(&ONES).copied()
}

pub fn works(told: &str) -> Works {
    let lines = told.lines().filter_map(|line| line.split_once(' '));
    let owned = |(name, answer): (&str, &str)| (name.to_owned(), answer.to_owned());
    lines.map(owned).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Power {
    pub set: BTreeMap<&'static str, String>,
    pub works: Works,
    pub trouble: Option<String>,
}

impl Power {
    fn told(&self, name: &str) -> &str {
        self.works.get(name).map_or("", String::as_str)
    }

    fn has(&self, name: &str) -> bool {
        !["", "none"].contains(&self.told(name))
    }

    pub fn has_a_battery(&self) -> bool {
        self.has("battery")
    }

    pub fn knows_what_runs(&self) -> bool {
        self.has("runs")
    }

    pub fn is_on(&self) -> bool {
        self.value(&MANAGE) == "yes" && self.told("runs") == "yes"
    }

    pub fn value(&self, setting: &Setting) -> &str {
        let mut alike = all().filter(|one| one.offers == setting.offers);
        let is_set = alike.any(|one| self.set.contains_key(one.name));
        let usual = match setting.offers {
            LID if !is_set => "",
            PROFILES if is_set => "balanced",
            _ if *setting == BUTTON && self.told("button") == "system" => "",
            _ if *setting == SCREENS_OFF_ON_BATTERY => self.value(&SCREENS_OFF),
            _ => setting.usual,
        };
        self.set.get(setting.name).map_or(usual, String::as_str)
    }

    fn is_there(&self, setting: &Setting) -> bool {
        match setting.file {
            _ if setting.offers == LID => self.has("lid"),
            _ if *setting == DIMS_TO && !self.has("backlight") => false,
            _ if *setting == CHARGE_LIMIT && !self.has("limit") => false,
            POWER => self.is_on() && (self.has_a_battery() || setting.name.contains(ON_CHARGER)),
            _ => true,
        }
    }

    pub fn pairs(&self) -> Vec<&'static [&'static Setting; 2]> {
        let pairs = PAIRS.iter().filter(|_| self.has_a_battery());
        pairs.filter(|[_, one]| self.is_there(one)).collect()
    }

    pub fn ones(&self) -> Vec<&'static Setting> {
        let halves = PAIRS.iter().filter(|_| !self.has_a_battery());
        let ones = halves.map(|[_, charger]| charger).chain(&ONES).copied();
        ones.filter(|one| self.is_there(one)).collect()
    }

    fn no_sleep(&self) -> Option<&'static str> {
        match self.told("sleep") {
            "no unsupported" => Some("cannot-sleep"),
            "no forbidden" => Some("may-not-sleep"),
            "no password" => Some("sleep-wants-a-password"),
            "no logind" => Some("no-logind"),
            _ => None,
        }
    }

    pub fn why_not(&self, setting: &Setting) -> Option<&'static str> {
        let sleeps = match setting.offers {
            LID => self.value(setting) != "stay-awake",
            _ => setting.name.starts_with("sleep-"),
        };
        let no_supply = *setting == SCREENS_OFF_ON_BATTERY && self.told("sleep") == "no logind";
        match setting.offers {
            _ if sleeps || no_supply => self.no_sleep(),
            PROFILES if !self.has("profiles") => Some("no-profiles"),
            _ if *setting == CHARGE_LIMIT && self.told("limit") == "no upower" => Some("no-upower"),
            _ => None,
        }
    }

    pub fn can_change(&self, setting: &Setting) -> bool {
        setting.offers == LID || self.why_not(setting).is_none()
    }

    pub fn lacks(&self) -> bool {
        let mut settings = all().filter(|setting| self.is_there(setting));
        settings.any(|setting| self.lacks_for(setting))
    }

    pub fn lacks_for(&self, setting: &Setting) -> bool {
        self.why_not(setting).is_some() || self.is_not_left(setting)
    }

    pub fn is_not_left(&self, setting: &Setting) -> bool {
        let holds = match setting {
            _ if setting.offers == LID => "lid",
            _ if *setting == BUTTON => "button",
            _ => return false,
        };
        !self.value(setting).is_empty() && self.told(holds) == "system"
    }

    pub fn is_on_the_charger(&self) -> bool {
        self.told("charger") == "yes"
    }

    fn charge(&self, speech: &Speech) -> String {
        let text = match self.told("charger") {
            "yes" => "on-the-charger",
            _ if self.has("watts") => "using",
            _ => "on-battery",
        };
        let percent = format!("{}%", self.told("battery"));
        let watts = self.told("watts");
        let told = [("percent", percent.into()), ("watts", watts.into())];
        speech.texts.with(text, told)
    }

    pub fn says(&self, speech: &Speech, setting: &Setting, value: &str) -> String {
        let knows = *setting == CHARGE_LIMIT && value == "yes" && self.has("limit-at");
        let value = if knows { self.told("limit-at") } else { value };
        words::value(speech, setting, value)
    }

    pub fn state(&self, speech: &Speech) -> String {
        let charge = self.has_a_battery().then(|| self.charge(speech));
        let profile = self.has("profile").then_some(self.told("profile"));
        let profile = profile.map(|now| self.says(speech, &PROFILE_ON_BATTERY, now));
        let told: Vec<String> = charge.into_iter().chain(profile).collect();
        told.join(" · ")
    }

    fn can(&self, value: &str, setting: &Setting) -> bool {
        match setting.offers {
            PROFILES => (self.told("profiles").split(' ')).any(|offered| offered == value),
            _ => value != "sleep" || self.no_sleep().is_none(),
        }
    }

    pub fn rows(&self, speech: &Speech, setting: &'static Setting) -> Vec<Row> {
        let row = |value: &&'static str| Row {
            label: self.says(speech, setting, value),
            below: String::new(),
            tag: String::new(),
            on: *value == self.value(setting),
            can: self.can(value, setting),
            act: Act::Set(setting, value),
        };
        setting.offers.iter().map(row).collect()
    }
}

pub struct Keeper {
    own: Option<PathBuf>,
    defaults: Vec<PathBuf>,
    path: Option<OsString>,
    asks: Option<JoinHandle<Works>>,
    is_too_old: bool,
    asks_at: Instant,
}

impl Keeper {
    pub fn named(named: impl Fn(&str) -> Option<OsString>, now: Instant) -> Keeper {
        let folders = named("XDG_CONFIG_DIRS").filter(|folders| !folders.is_empty());
        let folders = folders.unwrap_or_else(|| "/etc/xdg".into());
        let mut keeper = Keeper {
            own: bach_file::of_settings(&named).map(|config| config.join("bach")),
            defaults: env::split_paths(&folders)
                .map(|folder| folder.join("bach/wm.kdl"))
                .collect(),
            path: named("PATH"),
            asks: None,
            is_too_old: false,
            asks_at: now,
        };
        keeper.asks();
        keeper
    }

    fn program(&self) -> Command {
        let mut program = Command::new(PROGRAM);
        program.envs(self.path.iter().map(|path| ("PATH", path)));
        program.stdin(Stdio::null());
        program
    }

    fn asks(&mut self) {
        let mut program = self.program();
        self.asks = Some(thread::spawn(move || {
            let output = program.arg("works").output();
            let told = output.map_or_else(|_| NOT_THERE.into(), |output| output.stdout);
            works(&String::from_utf8_lossy(&told))
        }));
    }

    pub fn hears(&mut self, shown: bool, now: Instant) -> Option<Works> {
        if let Some(asks) = self.asks.take_if(|asks| asks.is_finished()) {
            self.asks_at = self.asks_at.max(now + ASKS_AGAIN);
            let is_too_old = std::mem::take(&mut self.is_too_old);
            return asks.join().ok().filter(|_| !is_too_old);
        }
        if shown && self.asks.is_none() && now >= self.asks_at {
            self.asks_at = now + ASKS_EVERY;
            self.asks();
        }
        None
    }

    pub fn wakes_at(&self, shown: bool, now: Instant) -> Option<Instant> {
        if self.asks.is_some() {
            return Some(now + ANSWERS_SOON);
        }
        shown.then_some(self.asks_at)
    }

    pub fn looks(&self, power: &mut Power) {
        let Some(own) = &self.own else { return };
        power.trouble = None;
        for (file, reader) in FILES {
            let path = own.join(file);
            let bytes = bach_file::read(&path);
            if let Err(problems) = understood(&path, &bytes, reader) {
                let first = problems.into_iter().next();
                power.trouble = power.trouble.take().or(first);
                continue;
            }
            let bytes = bytes.ok().flatten().unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes);
            for setting in all().chain([&MANAGE]) {
                if setting.file != file {
                    continue;
                }
                match value_in(&text, setting.name) {
                    Some(value) => power.set.insert(setting.name, value),
                    None => power.set.remove(setting.name),
                };
            }
        }
    }

    pub fn sets(
        &mut self,
        power: &mut Power,
        setting: &Setting,
        value: &str,
        now: Instant,
    ) -> Result<(), String> {
        let own = self.own.as_ref().ok_or(NO_HOME)?;
        let known = FILES.into_iter().find(|(file, _)| *file == setting.file);
        let (file, reader) = known.ok_or(NO_HOME)?;
        edits(&own.join(file), reader, |text| {
            with_value(text, setting.name, value)
        })?;
        let mut hopes = |name: &str, answer: &str| {
            if let Some(told) = power.works.get_mut(name) {
                *told = answer.to_owned();
            }
        };
        if setting.offers == LID {
            hopes("lid", "bach");
        } else if *setting == BUTTON {
            hopes("button", "bach");
        }
        self.is_too_old = self.asks.is_some();
        self.asks_at = now + ASKS_AGAIN;
        if *setting != MANAGE || value != "yes" {
            return Ok(());
        }
        if power.told("runs") == "no" {
            let mut program = self.program();
            program.stdout(Stdio::null()).stderr(Stdio::null());
            let started = program.process_group(0).spawn();
            let mut started = started.map_err(|error| format!("{PROGRAM}: {error}"))?;
            thread::spawn(move || started.wait());
            power.works.insert("runs".to_owned(), "yes".to_owned());
        }
        self.starts_at_login(&own.join("wm.kdl"))
    }

    fn starts_at_login(&self, own: &Path) -> Result<(), String> {
        let bytes = bach_file::read(own)?;
        let has_own = bytes.is_some();
        let default = || {
            let mut files = self.defaults.iter();
            files.find_map(|file| bach_file::read(file).ok().flatten())
        };
        let settings = bytes.or_else(default).map(|bytes| wm::read(&bytes));
        let starts = settings.is_some_and(|settings| {
            settings.is_ok_and(|wm| {
                let mut started = wm.autostart.iter().chain(&wm.autostart_always).flatten();
                started.any(|word| word.contains(PROGRAM))
            })
        });
        match (starts, has_own) {
            (true, _) => Ok(()),
            (false, false) => Err(NO_LOGIN.to_owned()),
            (false, true) => edits(own, wm::read, |text| {
                format!("{text}\nautostart \"{PROGRAM}\"\n")
            }),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

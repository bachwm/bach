use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

pub const LAPTOP: &str = "sleep yes\nbattery 64\ncharger no\nwatts 9\nprofile balanced\nprofiles power-saver balanced\nbacklight yes\nlimit off\nlimit-at 80\nlid bach\nbutton bach\nruns yes";
pub const DESKTOP: &str = "sleep yes\nbattery none\ncharger yes\nwatts none\nprofile none\nprofiles none\nbacklight none\nlimit none\nlimit-at none\nlid none\nbutton system\nruns yes";
pub const PROGRAMS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/bin");
const IN_WM: &str = "version 1\nautostart \"waybar\"\n";

pub struct Home(pub PathBuf);

impl Home {
    pub fn new() -> Self {
        static HOMES: AtomicU32 = AtomicU32::new(0);
        let number = HOMES.fetch_add(1, Ordering::Relaxed);
        let name = format!("bach-settings-power-{}-{number}", std::process::id());
        let home = env::temp_dir().join(name);
        fs::create_dir_all(&home).unwrap();
        Self(home)
    }

    pub fn named(&self, programs: &str) -> impl Fn(&str) -> Option<OsString> {
        |name| match name {
            "XDG_CONFIG_HOME" => Some(self.0.join("own").into()),
            "XDG_CONFIG_DIRS" => Some(self.0.join("etc").into()),
            "PATH" => Some(programs.into()),
            _ => None,
        }
    }

    fn keeper(&self, programs: &str) -> Keeper {
        Keeper::named(self.named(programs), Instant::now())
    }

    pub fn put(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn holds(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.0.join("own/bach").join(name)).ok()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn power(told: &str) -> Power {
    Power {
        works: works(told),
        ..Power::default()
    }
}

fn names(power: &Power) -> Vec<&'static str> {
    let pairs = power.pairs().into_iter().flatten().copied();
    let settings = pairs.chain(power.ones());
    settings.map(|setting| setting.name).collect()
}

fn hears(keeper: &mut Keeper, now: Instant) -> Works {
    let begun = Instant::now();
    loop {
        assert!(keeper.wakes_at(false, now).is_some());
        assert!(begun.elapsed() < Duration::from_secs(20));
        if let Some(told) = keeper.hears(false, now) {
            return told;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn named(name: &str) -> &'static Setting {
    all().find(|setting| setting.name == name).unwrap()
}

#[test]
fn what_is_shown_without_a_setting_is_what_the_template_says_and_every_offer_can_be_read() {
    let templates = [
        include_str!("../../../../share/bach/templates/power.kdl"),
        include_str!("../../../../share/bach/templates/config.kdl"),
    ];
    for setting in all().chain([&MANAGE]) {
        let at = FILES.iter().position(|(file, _)| *file == setting.file);
        let (template, reader) = (templates[at.unwrap()], FILES[at.unwrap()].1);
        let Setting { name, usual, .. } = setting;
        assert!(template.contains(&format!("\n/-{name} {usual}")), "{name}");
        for offer in setting.offers {
            let text = with_value("version 1\n", name, offer);
            assert!(reader(text.as_bytes()).is_ok(), "{text}");
        }
    }
}

#[test]
fn a_computer_shows_only_what_it_has_and_what_bach_does() {
    let mut laptop = power(LAPTOP);
    assert_eq!(names(&laptop).len(), all().count());
    for (has, lacks, name) in [
        ("backlight yes", "backlight none", "dim-on-battery-to"),
        ("limit off", "limit none", "charge-limit"),
    ] {
        let without = names(&power(&LAPTOP.replace(has, lacks)));
        assert!(names(&laptop).contains(&name) && !without.contains(&name));
    }
    laptop.set.insert("manage", "no".to_owned());
    let by_bach_itself = [
        "screens-off-on-battery-after-minutes",
        "screens-off-after-minutes",
        "lid-closed-on-battery",
        "lid-closed-on-charger",
        "lid-closed-with-monitors",
        "power-button",
    ];
    assert_eq!(names(&laptop), by_bach_itself);
    let stopped = power(&LAPTOP.replace("runs yes", "runs no"));
    assert_eq!(names(&stopped), by_bach_itself);
    let everywhere = ["screens-off-after-minutes", "power-button"];
    let desktop = ["profile-on-charger", "sleep-on-charger-after-minutes"]
        .iter()
        .chain(&everywhere);
    assert!(names(&power(DESKTOP)).iter().eq(desktop));
    assert_eq!(names(&Power::default()), everywhere);
}

#[test]
fn the_screens_go_off_on_battery_as_on_the_charger_until_a_time_of_its_own_is_set() {
    let mut laptop = power(LAPTOP);
    let both = |power: &Power| {
        [&SCREENS_OFF_ON_BATTERY, &SCREENS_OFF].map(|one| power.value(one).to_owned())
    };
    assert_eq!(both(&laptop), ["10", "10"]);
    laptop.set.insert(SCREENS_OFF.name, "30".to_owned());
    assert_eq!(both(&laptop), ["30", "30"]);
    laptop
        .set
        .insert(SCREENS_OFF_ON_BATTERY.name, "5".to_owned());
    assert_eq!(both(&laptop), ["5", "30"]);
}

#[test]
fn what_cannot_work_says_why_and_is_not_offered() {
    let lid = named("lid-closed-on-battery");
    let nearly_empty = named("sleep-at-battery");
    for (sleep, why) in [
        ("yes", None),
        ("no unsupported", Some("cannot-sleep")),
        ("no forbidden", Some("may-not-sleep")),
        ("no password", Some("sleep-wants-a-password")),
        ("no logind", Some("no-logind")),
    ] {
        let power = power(&LAPTOP.replace("sleep yes", &format!("sleep {sleep}")));
        for setting in [&ON_BATTERY, &ON_THE_CHARGER, nearly_empty, lid] {
            assert_eq!(power.why_not(setting), why, "{}", setting.name);
            let can = why.is_none() || setting == lid;
            assert_eq!(power.can_change(setting), can, "{}", setting.name);
        }
        for setting in [&BUTTON, named("battery-low"), &SCREENS_OFF] {
            assert_eq!(power.why_not(setting), None, "{}", setting.name);
        }
        let asks_logind = power.why_not(&SCREENS_OFF_ON_BATTERY);
        assert_eq!(asks_logind, why.filter(|why| *why == "no-logind"));
        assert_eq!(power.lacks(), why.is_some());
        let speech = Speech::named(|_| None);
        for setting in [&BUTTON, lid] {
            let grey = power.rows(&speech, setting).into_iter();
            let grey: Vec<String> = grey.filter(|row| !row.can).map(|row| row.label).collect();
            assert_eq!(grey, why.map(|_| "Sleep").as_slice());
        }
    }
}

#[test]
fn a_lid_or_a_button_that_the_system_keeps_is_named_only_when_it_was_set() {
    let mut power = power(&LAPTOP.replace(" bach", " system"));
    let lids = ["on-battery", "on-charger", "with-monitors"];
    let lids = lids.map(|when| named(&format!("lid-closed-{when}")));
    let values = |power: &Power| lids.map(|lid| power.value(lid).to_owned());
    assert_eq!(power.value(&BUTTON), "");
    assert_eq!(values(&power), [""; 3]);
    assert!(!power.lacks());
    power.set.insert(lids[1].name, "stay-awake".to_owned());
    let one_line_stands_for_all = ["sleep", "stay-awake", "stay-awake"];
    assert_eq!(values(&power), one_line_stands_for_all);
    assert!(lids.iter().all(|lid| power.is_not_left(lid)));
    assert!(!power.is_not_left(&BUTTON) && power.lacks());
    power.works.insert("lid".to_owned(), "bach".to_owned());
    assert!(!power.lacks());
    power.set.insert(BUTTON.name, "ask".to_owned());
    assert!(power.is_not_left(&BUTTON));
}

#[test]
fn one_profile_stands_for_both_and_only_what_the_computer_has_is_offered() {
    let speech = Speech::named(|_| None);
    let [battery, charger] = ["profile-on-battery", "profile-on-charger"].map(named);
    let mut power = power(LAPTOP);
    assert_eq!((power.value(battery), power.value(charger)), ("", ""));
    power.set.insert(battery.name, "power-saver".to_owned());
    assert_eq!(power.value(charger), "balanced", "one line stands for both");
    let can: Vec<bool> = power
        .rows(&speech, battery)
        .iter()
        .map(|row| row.can)
        .collect();
    assert_eq!(can, [true, true, false]);
    assert_eq!((power.why_not(battery), power.lacks()), (None, false));
    power.works.insert("profiles".to_owned(), "none".to_owned());
    assert_eq!(power.why_not(battery), Some("no-profiles"));
    assert!(power.lacks());
}

#[test]
fn a_limited_charge_is_told_in_percent_where_upower_names_them() {
    let speech = Speech::named(|_| None);
    let says = |told: &str| {
        let rows = power(told).rows(&speech, &CHARGE_LIMIT).into_iter();
        rows.map(|row| row.label).collect::<Vec<_>>()
    };
    assert_eq!(says(LAPTOP), ["To 80%", "Fully"]);
    let vague = LAPTOP.replace("limit-at 80", "limit-at none");
    assert_eq!(says(&vague), ["Not fully", "Fully"]);
    assert!(!power(&vague).lacks());
    let silent = power(&LAPTOP.replace("limit off", "limit no upower"));
    assert_eq!(silent.why_not(&CHARGE_LIMIT), Some("no-upower"));
    assert!(silent.lacks());
}

#[test]
fn the_battery_and_the_profile_are_told_in_a_few_words() {
    let speech = Speech::named(|_| None);
    let says = |told: &str| power(told).state(&speech);
    let laptop = LAPTOP.replace("profile balanced", "profile none");
    assert_eq!(says(LAPTOP), "64%, using 9 W · Balanced");
    assert_eq!(says(&laptop), "64%, using 9 W");
    assert_eq!(
        says(&laptop.replace("watts 9", "watts none")),
        "64%, on battery"
    );
    assert_eq!(
        says(&laptop.replace("charger no", "charger yes")),
        "64%, on the charger"
    );
    assert_eq!(says(DESKTOP), "");
    let desktop = DESKTOP.replace("profile none", "profile performance");
    assert_eq!(says(&desktop), "Performance");
    assert_eq!(says(""), "");
}

#[test]
fn the_files_say_what_is_set_and_a_mistake_changes_nothing() {
    let home = Home::new();
    let keeper = home.keeper(PROGRAMS);
    let mut power = power(LAPTOP);
    keeper.looks(&mut power);
    assert_eq!(
        (power.value(&ON_BATTERY), power.value(&MANAGE)),
        ("15", "yes")
    );
    home.put(
        "own/bach/power.kdl",
        "version 1\nmanage no\nsleep-on-battery-after-minutes 25\n",
    );
    home.put("own/bach/config.kdl", "version 1\npower-button shut-down\n");
    keeper.looks(&mut power);
    assert_eq!(
        (power.value(&ON_BATTERY), power.value(&MANAGE)),
        ("25", "no")
    );
    assert_eq!(power.value(&BUTTON), "shut-down");
    home.put("own/bach/power.kdl", "version 1\nmanage perhaps\n");
    keeper.looks(&mut power);
    assert_eq!(power.value(&ON_BATTERY), "25");
    let trouble = power.trouble.clone().unwrap();
    assert!(trouble.contains("power.kdl:2:8"), "{trouble}");
    fs::remove_dir_all(home.0.join("own")).unwrap();
    keeper.looks(&mut power);
    assert_eq!((power.value(&BUTTON), &power.trouble), ("ask", &None));
}

#[test]
fn a_choice_changes_one_value_of_one_file() {
    let home = Home::new();
    let mut keeper = home.keeper(PROGRAMS);
    let mut power = power(&LAPTOP.replace(" bach", " system"));
    let now = Instant::now();
    let mut sets = |power: &mut Power, setting, value| keeper.sets(power, setting, value, now);
    let written = "version 1\nbattery-low 20 // percent\n";
    home.put("own/bach/power.kdl", written);
    assert_eq!(sets(&mut power, named("battery-low"), "30"), Ok(()));
    let changed = written.replace("20", "30");
    assert_eq!(home.holds("power.kdl"), Some(changed));
    assert_eq!(home.holds("config.kdl"), None);
    assert_eq!(sets(&mut power, &BUTTON, "ask"), Ok(()));
    let made = "version 1\npower-button ask\n";
    assert_eq!(home.holds("config.kdl").as_deref(), Some(made));
    let told = |power: &Power, name: &str| power.told(name).to_owned();
    assert_eq!(told(&power, "button"), "bach", "until the next answer");
    assert_eq!(told(&power, "lid"), "system");
    let wrong = "version 1\npower-button perhaps\n";
    home.put("own/bach/config.kdl", wrong);
    let why = sets(&mut power, &BUTTON, "ask").unwrap_err();
    assert!(why.contains("config.kdl:2:14"), "{why}");
    assert_eq!(home.holds("config.kdl").as_deref(), Some(wrong));
    let begun = Instant::now();
    while keeper.wakes_at(false, now).is_some() {
        assert!(begun.elapsed() < Duration::from_secs(20));
        let older = keeper.hears(false, now);
        assert_eq!(older, None, "an answer from before the click is not taken");
        thread::sleep(Duration::from_millis(2));
    }
    let homeless = Keeper::named(|_| None, now).sets(&mut power, &BUTTON, "ask", now);
    assert_eq!(homeless, Err(NO_HOME.to_owned()));
}

#[test]
fn switched_on_it_runs_at_once_and_after_each_login() {
    let line = "\nautostart \"bach-power\"\n";
    let both = format!("{IN_WM}{line}");
    let started = "version 1\nautostart-always \"sh\" \"-c\" \"exec bach-power\"\n";
    let now = Instant::now();
    for (own, default, wanted, after) in [
        (Some(IN_WM), None, Ok(()), Some(&*both)),
        (Some(IN_WM), Some(started), Ok(()), Some(&*both)),
        (Some(started), None, Ok(()), Some(started)),
        (None, Some(started), Ok(()), None),
        (None, Some(IN_WM), Err(NO_LOGIN), None),
        (None, None, Err(NO_LOGIN), None),
    ] {
        let home = Home::new();
        own.inspect(|text| home.put("own/bach/wm.kdl", text));
        default.inspect(|text| home.put("etc/bach/wm.kdl", text));
        let mut keeper = home.keeper(PROGRAMS);
        let mut power = power(&LAPTOP.replace("runs yes", "runs no"));
        for _ in 0..2 {
            let done = keeper.sets(&mut power, &MANAGE, "yes", now);
            assert_eq!(done, wanted.map_err(str::to_owned));
            keeper.looks(&mut power);
            assert!(power.is_on());
            assert_eq!(home.holds("wm.kdl").as_deref(), after);
            assert_eq!(keeper.sets(&mut power, &MANAGE, "no", now), Ok(()));
        }
    }
}

#[test]
fn one_that_runs_or_may_run_is_not_started_again_and_is_there_after_the_next_login() {
    let line = format!("{IN_WM}\nautostart \"bach-power\"\n");
    for (told, on) in [(LAPTOP, true), ("", false)] {
        let home = Home::new();
        home.put("own/bach/wm.kdl", IN_WM);
        let mut keeper = home.keeper("/nowhere");
        let mut power = power(told);
        power.set.insert("manage", "no".to_owned());
        let done = keeper.sets(&mut power, &MANAGE, "yes", Instant::now());
        assert_eq!(done, Ok(()));
        keeper.looks(&mut power);
        assert_eq!(power.is_on(), on);
        assert_eq!(home.holds("wm.kdl").as_ref(), Some(&line));
    }
}

#[test]
fn where_bach_power_is_missing_the_switch_says_so() {
    let home = Home::new();
    let mut keeper = home.keeper(&home.0.display().to_string());
    let now = Instant::now();
    let mut power = Power {
        works: hears(&mut keeper, now),
        ..Power::default()
    };
    let why = keeper.sets(&mut power, &MANAGE, "yes", now).unwrap_err();
    assert!(why.starts_with("bach-power: "), "{why}");
    keeper.looks(&mut power);
    assert!(!power.is_on());
}

#[test]
fn the_check_is_asked_at_the_start_and_again_only_while_the_page_is_open() {
    let home = Home::new();
    let mut keeper = home.keeper(PROGRAMS);
    let begun = Instant::now();
    assert_eq!(hears(&mut keeper, begun), works(LAPTOP));
    assert_eq!(keeper.wakes_at(false, begun), None);
    let next = keeper.wakes_at(true, begun).unwrap();
    assert!(next > begun);
    assert_eq!(keeper.hears(false, next), None);
    assert_eq!(keeper.wakes_at(false, next), None);
    assert_eq!(keeper.hears(true, next), None);
    assert!(keeper.wakes_at(false, next).is_some(), "it is asked");
}

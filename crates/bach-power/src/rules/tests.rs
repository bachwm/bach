use super::*;

const MINUTE: Duration = Duration::from_secs(60);

struct Bench {
    rules: Rules,
    now: Instant,
}

fn battery(percent: u8) -> Reading {
    Reading {
        charger: false,
        falling: true,
        percent: Some(percent),
    }
}

fn charging(percent: u8) -> Reading {
    Reading {
        charger: true,
        falling: false,
        percent: Some(percent),
    }
}

fn warns(level: Level, percent: u8) -> Option<Due> {
    Some(Due::Warn { level, percent })
}

const SAVER: Option<Due> = Some(Due::Profile(Profile::PowerSaver));
const BALANCED: Option<Due> = Some(Due::Profile(Profile::Balanced));
const UNUSED: Option<Due> = Some(Due::Sleep(Why::Unused));
const EMPTY: Option<Due> = Some(Due::Sleep(Why::Empty));

impl Bench {
    fn new(settings: Power) -> Bench {
        Bench {
            rules: Rules::new(settings, MINUTE),
            now: Instant::now(),
        }
    }

    fn passes(&mut self, seconds: u64) {
        self.now += Duration::from_secs(seconds);
    }

    fn does(&mut self, worked: bool) -> Option<Due> {
        let due = self.rules.due(self.now)?;
        self.rules.done(due, worked, self.now);
        Some(due)
    }

    fn at(&mut self, reading: Reading) -> Option<Due> {
        self.rules.power(reading);
        self.does(true)
    }
}

#[test]
fn each_warning_comes_once_on_the_way_down() {
    let mut bench = Bench::new(Power::default());
    assert_eq!(bench.at(battery(16)), None);
    assert_eq!(bench.at(battery(15)), warns(Level::Low, 15));
    assert_eq!(bench.at(battery(15)), None);
    assert_eq!(bench.at(battery(6)), None);
    assert_eq!(bench.at(battery(5)), warns(Level::VeryLow, 5));
    assert_eq!(bench.at(battery(6)), None);
    assert_eq!(bench.at(battery(5)), None);
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    assert_eq!(bench.at(battery(2)), None);
}

#[test]
fn a_battery_that_is_very_low_at_the_start_gives_one_warning_and_not_two() {
    let mut bench = Bench::new(Power::default());
    assert_eq!(bench.at(battery(4)), warns(Level::VeryLow, 4));
    assert_eq!(bench.at(battery(4)), None);
}

#[test]
fn the_computer_sleeps_a_minute_after_the_last_warning() {
    let mut bench = Bench::new(Power::default());
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    assert!(bench.rules.hurries());
    bench.passes(59);
    assert_eq!(bench.at(battery(3)), None);
    bench.passes(1);
    assert_eq!(bench.at(battery(2)), EMPTY);
    assert_eq!(bench.at(battery(2)), None);
    bench.passes(60);
    assert_eq!(bench.at(battery(2)), EMPTY);
}

#[test]
fn the_charger_stops_the_sleep_and_takes_the_warning_back() {
    let mut bench = Bench::new(Power::default());
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    bench.passes(30);
    assert_eq!(bench.at(charging(3)), Some(Due::TakeBack));
    assert!(!bench.rules.hurries());
    bench.passes(600);
    assert_eq!(bench.at(charging(3)), None);
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    assert_eq!(bench.at(battery(3)), None);
}

#[test]
fn a_charger_that_is_too_weak_does_not_stop_the_warnings() {
    let mut bench = Bench::new(Power::default());
    let weak = |percent| Reading {
        charger: true,
        ..battery(percent)
    };
    assert_eq!(bench.at(weak(5)), warns(Level::VeryLow, 5));
    assert_eq!(bench.at(weak(3)), warns(Level::Last, 3));
    bench.passes(60);
    assert_eq!(bench.at(weak(3)), EMPTY);
}

#[test]
fn a_battery_that_climbs_a_little_begins_the_last_minute_anew() {
    let mut bench = Bench::new(Power::default());
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    bench.passes(30);
    assert_eq!(bench.at(battery(4)), warns(Level::VeryLow, 4));
    assert_eq!(bench.at(battery(4)), None);
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    bench.passes(30);
    assert_eq!(bench.at(battery(3)), None);
    bench.passes(30);
    assert_eq!(bench.at(battery(3)), EMPTY);
}

#[test]
fn the_last_minute_runs_also_when_nobody_shows_the_warning() {
    let mut bench = Bench::new(Power::default());
    bench.rules.power(battery(3));
    assert_eq!(bench.does(false), warns(Level::Last, 3));
    bench.passes(59);
    assert_eq!(bench.does(true), None);
    bench.passes(1);
    assert_eq!(bench.does(true), EMPTY);
}

#[test]
fn a_last_warning_that_no_longer_holds_does_not_stay_on_the_screen() {
    let mut bench = Bench::new(Power::default());
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    bench.rules.follow(Power {
        sleeps_at: 0,
        ..Power::default()
    });
    assert_eq!(bench.does(false), warns(Level::VeryLow, 3));
    bench.passes(60);
    assert_eq!(bench.does(true), warns(Level::VeryLow, 3));
    bench.passes(600);
    assert_eq!(bench.does(true), None);

    let only_the_last = Power {
        low: 0,
        very_low: 0,
        ..Power::default()
    };
    let mut bench = Bench::new(only_the_last);
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    assert_eq!(bench.at(battery(4)), Some(Due::TakeBack));
    assert_eq!(bench.at(battery(4)), None);
}

#[test]
fn a_saved_file_says_what_holds_now_and_gives_a_whole_last_minute() {
    let mut bench = Bench::new(Power::default());
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    bench.passes(59);
    bench.rules.follow(Power::default());
    assert_eq!(bench.does(true), None);
    bench.rules.follow(Power {
        sleeps_at: 4,
        ..Power::default()
    });
    assert_eq!(bench.does(true), warns(Level::Last, 3));
    bench.passes(59);
    assert_eq!(bench.does(true), None);
    bench.passes(1);
    assert_eq!(bench.does(true), EMPTY);
}

#[test]
fn a_computer_that_turns_unused_in_its_last_minute_keeps_that_minute() {
    let mut bench = Bench::new(Power::default());
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    bench.passes(10);
    bench.rules.unused(true);
    assert_eq!(bench.at(battery(3)), None);
    bench.passes(50);
    assert_eq!(bench.at(battery(3)), EMPTY);
    assert_eq!(bench.at(battery(3)), None);
}

#[test]
fn a_warning_that_nobody_showed_is_tried_again_after_a_minute() {
    let mut bench = Bench::new(Power::default());
    bench.rules.power(battery(10));
    assert_eq!(bench.does(false), warns(Level::Low, 10));
    bench.passes(59);
    assert_eq!(bench.does(true), None);
    bench.passes(1);
    assert_eq!(bench.does(true), warns(Level::Low, 10));
    assert_eq!(bench.does(true), None);
}

#[test]
fn the_last_minute_waits_neither_for_a_failed_warning_nor_for_a_refused_sleep() {
    let mut bench = Bench::new(Power::default());
    bench.rules.power(battery(5));
    bench.rules.unused(true);
    assert_eq!(bench.does(false), warns(Level::VeryLow, 5));
    assert_eq!(bench.does(false), UNUSED);
    bench.rules.power(battery(3));
    assert_eq!(bench.does(false), warns(Level::Last, 3));
    bench.passes(59);
    assert_eq!(bench.does(false), None);
    bench.passes(1);
    assert_eq!(bench.does(false), EMPTY);
    assert_eq!(bench.does(false), None);
}

#[test]
fn a_failed_warning_does_not_hold_the_next_one_back() {
    let mut bench = Bench::new(Power {
        low: 6,
        ..Power::default()
    });
    bench.rules.power(battery(6));
    assert_eq!(bench.does(false), warns(Level::Low, 6));
    bench.passes(10);
    assert_eq!(bench.at(battery(6)), None);
    assert_eq!(bench.at(battery(5)), warns(Level::VeryLow, 5));
}

#[test]
fn after_the_wake_up_there_is_a_minute_to_find_the_charger() {
    let mut bench = Bench::new(Power::default());
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    bench.passes(60);
    assert_eq!(bench.at(battery(3)), EMPTY);
    bench.passes(1);
    bench.rules.woke();
    assert_eq!(bench.at(battery(3)), warns(Level::Last, 3));
    bench.passes(59);
    assert_eq!(bench.at(battery(3)), None);
    bench.passes(1);
    assert_eq!(bench.at(battery(3)), EMPTY);
}

#[test]
fn an_unused_computer_sleeps_and_is_asked_again_each_minute_until_it_did() {
    let mut bench = Bench::new(Power::default());
    assert_eq!(bench.at(battery(80)), None);
    bench.rules.unused(true);
    assert_eq!(bench.does(false), UNUSED);
    bench.passes(59);
    assert_eq!(bench.does(false), None);
    bench.passes(1);
    assert_eq!(bench.does(true), UNUSED);
    bench.rules.woke();
    bench.passes(60);
    assert_eq!(bench.does(true), None);
}

#[test]
fn someone_who_comes_back_keeps_the_computer_awake() {
    let mut bench = Bench::new(Power::default());
    bench.rules.power(battery(80));
    bench.rules.unused(true);
    bench.rules.unused(false);
    assert_eq!(bench.does(true), None);
}

#[test]
fn the_time_without_use_depends_on_the_charger() {
    let settings = Power {
        on_the_charger_after_minutes: 90,
        ..Power::default()
    };
    let mut bench = Bench::new(settings);
    assert_eq!(bench.rules.wants(), Some(90 * MINUTE));
    bench.rules.power(battery(50));
    assert_eq!(bench.rules.wants(), Some(15 * MINUTE));
    bench.rules.power(charging(50));
    bench.rules.follow(Power::default());
    assert_eq!(bench.rules.wants(), None);
    bench.rules.unused(true);
    assert_eq!(bench.does(true), None);
}

#[test]
fn a_zero_switches_each_thing_off() {
    let never = Power {
        manage: true,
        profile_on_battery: None,
        profile_on_the_charger: None,
        charge_limit: None,
        dims_to: 0,
        on_battery_after_minutes: 0,
        on_the_charger_after_minutes: 0,
        low: 0,
        very_low: 0,
        sleeps_at: 0,
    };
    let mut bench = Bench::new(never);
    bench.rules.unused(true);
    assert_eq!(bench.at(battery(0)), None);
    bench.rules.follow(Power {
        sleeps_at: 3,
        ..never
    });
    assert_eq!(bench.does(true), warns(Level::Last, 0));
    bench.rules.follow(never);
    assert_eq!(bench.does(true), Some(Due::TakeBack));
    bench.passes(60);
    assert_eq!(bench.does(true), None);
}

#[test]
fn who_leaves_it_to_another_program_gets_no_warning_and_no_sleep() {
    let saves = Power {
        profile_on_battery: Some(Profile::PowerSaver),
        ..Power::default()
    };
    let nothing = Power {
        manage: false,
        ..saves
    };
    let mut bench = Bench::new(nothing);
    bench.rules.unused(true);
    assert_eq!(bench.at(battery(3)), None);
    assert_eq!(bench.rules.wants(), None);
    for _ in 0..2 {
        bench.rules.follow(saves);
        assert_eq!(bench.at(battery(10)), SAVER);
        assert_eq!(bench.at(battery(10)), warns(Level::Low, 10));
        bench.rules.follow(nothing);
        assert_eq!(bench.does(true), Some(Due::TakeBack));
        assert_eq!(bench.does(true), None);
    }
}

#[test]
fn a_profile_is_set_once_and_again_when_the_charger_or_its_own_setting_changes() {
    let mut bench = Bench::new(Power {
        profile_on_battery: Some(Profile::PowerSaver),
        ..Power::default()
    });
    assert_eq!(bench.at(battery(80)), SAVER);
    assert_eq!(bench.at(battery(79)), None);
    assert_eq!(bench.at(charging(79)), BALANCED);
    assert_eq!(bench.at(charging(80)), None);
    bench.rules.follow(Power {
        low: 20,
        ..bench.rules.settings()
    });
    assert_eq!(bench.does(true), None);
    bench.rules.follow(Power {
        profile_on_battery: Some(Profile::Balanced),
        ..bench.rules.settings()
    });
    assert_eq!(bench.does(true), None);
    assert_eq!(bench.at(battery(80)), BALANCED);
    bench.passes(600);
    assert_eq!(bench.does(true), None);
    bench.rules.follow(Power::default());
    assert_eq!(bench.does(true), None);
}

#[test]
fn the_screen_is_dimmed_on_battery_alone_and_only_while_the_file_says_so() {
    let dims = |dims_to| Power {
        dims_to,
        ..Power::default()
    };
    let light = |percent| Some(Due::Light(percent));
    let mut bench = Bench::new(dims(70));
    assert_eq!(bench.at(charging(80)), None);
    assert_eq!(bench.at(battery(80)), light(70));
    assert_eq!(bench.at(battery(79)), None);
    bench.rules.follow(dims(50));
    assert_eq!(bench.does(false), light(50));
    bench.passes(59);
    assert_eq!(bench.does(true), None);
    bench.passes(1);
    assert_eq!(bench.does(true), light(50));
    assert_eq!(bench.at(charging(80)), light(FULL));
    assert_eq!(bench.at(charging(80)), None);
    assert_eq!(bench.at(battery(80)), light(50));
    for settings in [
        dims(0),
        Power {
            manage: false,
            ..dims(50)
        },
    ] {
        bench.rules.follow(settings);
        assert_eq!(bench.does(true), light(FULL));
        bench.rules.follow(dims(50));
        assert_eq!(bench.does(true), light(50));
    }
}

#[test]
fn the_charge_is_limited_once_and_left_alone_without_the_setting() {
    let limits = |charge_limit| Power {
        charge_limit,
        ..Power::default()
    };
    let limit = |on| Some(Due::Limit(on));
    let mut bench = Bench::new(limits(None));
    assert_eq!(bench.at(charging(80)), None);
    bench.rules.follow(limits(Some(true)));
    assert_eq!(bench.does(false), limit(true));
    assert_eq!(bench.does(true), None);
    bench.passes(60);
    assert_eq!(bench.does(true), limit(true));
    assert_eq!(bench.at(battery(80)), None);
    bench.rules.follow(limits(Some(false)));
    assert_eq!(bench.does(true), limit(false));
    for nothing in [
        limits(None),
        Power {
            manage: false,
            ..limits(Some(false))
        },
    ] {
        bench.rules.follow(nothing);
        assert_eq!(bench.does(true), None);
        bench.rules.follow(limits(Some(false)));
        assert_eq!(bench.does(true), limit(false), "it is written again");
    }
}

#[test]
fn a_profile_that_nobody_set_is_tried_again_after_a_minute_or_with_the_charger() {
    let mut bench = Bench::new(Power {
        profile_on_battery: Some(Profile::PowerSaver),
        ..Power::default()
    });
    bench.rules.power(battery(80));
    assert_eq!(bench.does(false), SAVER);
    bench.passes(59);
    assert_eq!(bench.does(true), None);
    bench.rules.power(charging(80));
    assert_eq!(bench.does(false), BALANCED);
    bench.passes(60);
    assert_eq!(bench.does(true), BALANCED);
    bench.passes(60);
    assert_eq!(bench.does(true), None);
}

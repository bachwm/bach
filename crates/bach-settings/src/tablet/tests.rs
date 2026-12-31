use std::thread;
use std::time::{Duration, Instant};

use super::*;
use crate::power::tests::{Home, PROGRAMS};

const CONFIG: &str = "own/bach/config.kdl";
const PICKER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/picker");
const OPEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/open-picker");
const BROKEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/broken-picker");

#[test]
fn the_file_says_for_which_hand_the_tablet_lies_and_a_mistake_changes_nothing() {
    let home = Home::new();
    let keeper = Keeper::named(home.named(PROGRAMS));
    let looks = |hand: &mut Hand| {
        keeper.looks(hand);
        (hand.left_handed, hand.trouble.clone())
    };
    let mut hand = Hand::default();
    assert_eq!(looks(&mut hand), (false, None));
    home.put(CONFIG, "version 1\ntablet {\n    left-handed yes\n}\n");
    assert_eq!(looks(&mut hand), (true, None));
    home.put(CONFIG, "version 1\ntablet {\n    left-handed perhaps\n}\n");
    let (left_handed, trouble) = looks(&mut hand);
    assert!(left_handed);
    assert!(trouble.is_some_and(|why| why.contains("config.kdl:3:17")));
    home.put(CONFIG, "version 1\nmouse {\n    left-handed yes\n}\n");
    assert_eq!(looks(&mut hand), (false, None));
    home.put(CONFIG, "version 1\ntablet {\n    left-handed yes\n}\n");
    assert_eq!(looks(&mut hand), (true, None));
    home.put(CONFIG, "version 1\ntablet {\n    left-handed no\n}\n");
    assert_eq!(looks(&mut hand), (false, None));
}

#[test]
fn a_click_on_the_hand_changes_one_value_of_config_kdl() {
    let home = Home::new();
    let keeper = Keeper::named(home.named(PROGRAMS));
    assert_eq!(keeper.turns(true), Ok(()));
    let made = "version 1\ntablet {\n    left-handed yes\n}\n";
    assert_eq!(home.holds(FILE).as_deref(), Some(made));
    let written = "version 1\ntablet {\n    button 1 \"Ctrl+z\" // undo\n}\npower-button ask\n";
    home.put(CONFIG, written);
    assert_eq!(keeper.turns(true), Ok(()));
    let turned = written.replace("tablet {\n", "tablet {\n    left-handed yes\n");
    assert_eq!(home.holds(FILE), Some(turned.clone()));
    assert_eq!(keeper.turns(false), Ok(()));
    let back = turned.replace("yes", "no");
    assert_eq!(home.holds(FILE), Some(back));
    let wrong = "version 1\ntablet {\n    left-handed perhaps\n}\n";
    home.put(CONFIG, wrong);
    assert!(keeper.turns(true).is_err());
    assert_eq!(home.holds(FILE).as_deref(), Some(wrong));
    let homeless = Keeper::named(|_| None).turns(true);
    assert_eq!(homeless, Err(NO_HOME.to_owned()));
}

#[test]
fn the_button_starts_the_picker_and_says_when_it_fails() {
    let home = Home::new();
    let selects = |programs: &str| {
        let mut keeper = Keeper::named(home.named(programs));
        assert_eq!(keeper.failed(), None);
        keeper.selects();
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(10) {
            let failed = keeper.failed();
            if keeper.picker.is_none() {
                return failed;
            }
            thread::sleep(Duration::from_millis(2));
        }
        panic!("the picker does not end");
    };
    assert_eq!(selects(PICKER), None);
    let why = selects(BROKEN);
    assert_eq!(why.as_deref(), Some("bach-tablet: exit status: 1"));
    let missing = io::Error::from_raw_os_error(2);
    assert_eq!(selects(PROGRAMS), Some(format!("bach-tablet: {missing}")));
}

fn clicks(keeper: &mut Keeper) -> u32 {
    keeper.selects();
    keeper.picker.as_ref().unwrap().as_ref().unwrap().id()
}

fn closes(keeper: &mut Keeper) {
    let picker = keeper.picker.as_mut().unwrap().as_mut().unwrap();
    picker.kill().unwrap();
    picker.wait().unwrap();
}

#[test]
fn a_second_click_starts_another_picker_only_once_the_first_is_closed() {
    let home = Home::new();
    let mut keeper = Keeper::named(home.named(OPEN));
    let (first, second) = (clicks(&mut keeper), clicks(&mut keeper));
    closes(&mut keeper);
    let third = clicks(&mut keeper);
    closes(&mut keeper);
    assert_eq!(first, second);
    assert_ne!(first, third);
}

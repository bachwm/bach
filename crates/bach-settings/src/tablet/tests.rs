use std::thread;
use std::time::{Duration, Instant};

use super::*;
use crate::power::tests::{Home, PROGRAMS};

const PICKER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/picker");
const OPEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/open-picker");
const BROKEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/broken-picker");

#[test]
fn the_button_starts_the_picker_and_says_when_it_fails() {
    let home = Home::new();
    let selects = |programs: &str| {
        let mut picker = Picker::named(home.named(programs));
        assert_eq!(picker.failed(), None);
        picker.starts();
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(10) {
            let failed = picker.failed();
            if picker.runs.is_none() {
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

fn clicks(picker: &mut Picker) -> u32 {
    picker.starts();
    picker.runs.as_ref().unwrap().as_ref().unwrap().id()
}

fn closes(picker: &mut Picker) {
    let runs = picker.runs.as_mut().unwrap().as_mut().unwrap();
    runs.kill().unwrap();
    runs.wait().unwrap();
}

#[test]
fn a_second_click_starts_another_picker_only_once_the_first_is_closed() {
    let home = Home::new();
    let mut picker = Picker::named(home.named(OPEN));
    let (first, second) = (clicks(&mut picker), clicks(&mut picker));
    closes(&mut picker);
    let third = clicks(&mut picker);
    closes(&mut picker);
    assert_eq!(first, second);
    assert_ne!(first, third);
}

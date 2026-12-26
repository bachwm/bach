use std::path::Path;

use super::*;
use crate::wm::{Spot, told_line};

fn screen() -> Spot {
    Spot {
        x: 0,
        y: 0,
        width: 1024,
        height: 768,
    }
}

fn starts(lines: &[String]) -> String {
    let mut printed = String::from("bach: hello\n");
    for line in lines {
        printed.push_str(line);
        printed.push('\n');
    }
    printed
}

fn whole() -> String {
    told_line(&[(1, 1), (1, 1)], &[screen()])
}

#[test]
fn every_start_must_be_told_both_committed_windows_and_the_screen() {
    assert!(untold(&starts(&vec![whole(); STARTS])).is_empty());
    for wrong in [
        told_line(&[(0, 0), (0, 0)], &[screen()]),
        told_line(&[(1, 1), (0, 0)], &[screen()]),
        told_line(&[(1, 1)], &[screen()]),
        told_line(&[(1, 1), (1, 1), (1, 1)], &[screen()]),
        told_line(&[(1, 1), (1, 1)], &[]),
        told_line(&[(1, 1), (1, 1)], &[screen(), screen()]),
    ] {
        for at in 0..STARTS {
            let mut lines = vec![whole(); STARTS];
            if let Some(line) = lines.get_mut(at) {
                *line = wrong.clone();
            }
            assert_eq!(untold(&starts(&lines)).len(), 1, "{wrong} at {at}");
        }
    }
}

#[test]
fn each_start_that_took_control_must_say_what_it_was_told() {
    assert_eq!(untold("bach: hello\n").len(), 1);
    assert_eq!(untold(&starts(&vec![whole(); STARTS - 1])).len(), 1);
    assert_eq!(untold(&starts(&vec![whole(); STARTS + 1])).len(), 1);
}

#[test]
fn the_process_must_be_a_number() {
    assert_eq!(
        process("window manager: in control\nprocess: 182\n"),
        Some(182)
    );
    assert_eq!(process("window manager: in control\n"), None);
    assert_eq!(process("window manager: in control\nprocess: none\n"), None);
    assert_eq!(process("window manager: in control process: 182\n"), None);
}

#[test]
fn the_black_box_must_hold_the_life_and_never_the_program() {
    let program = Path::new("/target/debug/xtask");
    let whole = RECORDED.join("\n");
    assert!(unrecorded(&whole, program).is_empty());
    assert_eq!(unrecorded("", program).len(), RECORDED.len());
    assert_eq!(
        unrecorded(&format!("{whole}\n/target/debug/xtask"), program).len(),
        1
    );
    assert_eq!(
        unrecorded(&format!("{whole}\nwayland-wm"), program).len(),
        1
    );
}

fn retried(broke: usize, pauses: &[&str]) -> String {
    let mut recording = format!("{BROKE}\n{RESTART_ASKED}\n");
    for at in 0..broke {
        recording.push_str(BROKE);
        recording.push('\n');
        if let Some(pause) = at.checked_sub(1).and_then(|at| pauses.get(at)) {
            recording.push_str(pause);
            recording.push('\n');
        }
    }
    recording
}

#[test]
fn five_broken_rules_with_growing_pauses_follow_the_last_restart_by_hand() {
    assert!(unretried(&retried(5, &PAUSES)).is_empty());
    assert_eq!(unretried(&retried(4, &PAUSES)).len(), 1);
    assert_eq!(unretried(&retried(6, &PAUSES)).len(), 1);
    assert_eq!(unretried(&retried(5, &[])).len(), 3);
    let [one, two, four] = PAUSES;
    assert_eq!(unretried(&retried(5, &[one, four, two])).len(), 1);
    assert_eq!(unretried(&retried(5, &[one, two])).len(), 1);
    assert_eq!(unretried(&format!("{BROKE}\n")).len(), 1);
}

#[test]
fn anything_told_during_an_open_round_is_a_problem() {
    let steady = vec![
        crate::wm::round_line(1, "manage", 2, 1),
        whole(),
        crate::wm::round_line(2, "render", 2, 1),
    ];
    assert!(unsteady(&steady).is_empty());
    let mut shaken = steady.clone();
    shaken.push(format!("{}3: an output", crate::wm::DURING));
    shaken.push(format!("{}5: a window closed", crate::wm::DURING));
    assert_eq!(unsteady(&shaken).len(), 2);
}

#[test]
fn a_process_s_parent_and_state_are_read_from_its_stat() {
    let one = stat("182 (xtask) S 171 182 1 0 -1 4194560 300").unwrap();
    assert_eq!((one.pid, one.parent, one.state), (182, 171, 'S'));
    let odd = stat("190 (a) b (c)) Z 1 190 1 0").unwrap();
    assert_eq!((odd.pid, odd.parent, odd.state), (190, 1, 'Z'));
    assert!(stat("190 xtask S 1").is_none());
    assert!(stat("").is_none());
}

#[test]
fn handles_and_threads_must_not_change_and_memory_may_grow_a_little() {
    let before = Look {
        handles: 40,
        threads: 3,
        resident_kb: 20_000,
    };
    assert!(grown("bach", before, before).is_empty());
    let little = Look {
        resident_kb: 21_024,
        ..before
    };
    assert!(grown("bach", before, little).is_empty());
    let much = Look {
        resident_kb: 21_025,
        ..before
    };
    assert_eq!(grown("bach", before, much).len(), 1);
    let leaked = Look {
        handles: 41,
        threads: 4,
        ..before
    };
    assert_eq!(grown("bach", before, leaked).len(), 2);
}

#[test]
fn every_replacement_must_be_told_both_windows_and_the_screen() {
    let mut lines = vec![told_line(&[], &[screen()])];
    lines.extend((0..=1_000).map(|_| whole()));
    assert!(replaced(&lines, 1_000).is_empty());
    let mut wrong = lines.clone();
    if let Some(line) = wrong.get_mut(502) {
        *line = told_line(&[(1, 1)], &[screen()]);
    }
    let problems = replaced(&wrong, 1_000);
    assert_eq!(problems.len(), 1);
    assert!(
        problems
            .iter()
            .all(|problem| problem.contains("restart 501 "))
    );
    let mut warm = lines.clone();
    if let Some(line) = warm.get_mut(1) {
        *line = told_line(&[(1, 1), (1, 1)], &[]);
    }
    assert!(
        replaced(&warm, 1_000)
            .iter()
            .all(|problem| problem.contains("warm-up"))
    );
    assert_eq!(replaced(&warm, 1_000).len(), 1);
    lines.pop();
    assert_eq!(replaced(&lines, 1_000).len(), 1);
}

#[test]
fn a_program_that_hears_of_another_session_is_a_problem() {
    let told = b"HOME=/root\0XDG_SESSION_TYPE=wayland\0XDG_CURRENT_DESKTOP=Bach\0ELECTRON_OZONE_PLATFORM_HINT=auto\0DISPLAY=:0\0BACH_SOCKET=/run/bach-vm-runtime/bach-wayland-1.sock\0";
    assert_eq!(misled(told), Vec::<String>::new());
    let elsewhere = String::from_utf8_lossy(told).replace("=:0", "=:7");
    assert_eq!(
        misled(elsewhere.as_bytes()),
        ["the window manager was started with DISPLAY as Some(\":7\"), not Some(\":0\")"]
    );
    let on_a_console = String::from_utf8_lossy(told).replace("=wayland", "=tty");
    assert_eq!(
        misled(on_a_console.as_bytes()),
        [
            "the window manager was started with XDG_SESSION_TYPE as Some(\"tty\"), not Some(\"wayland\")"
        ]
    );
    assert_eq!(misled(b"").len(), 5);
}

#[test]
fn a_screen_on_which_nothing_changes_may_draw_only_a_sign_of_life() {
    let screen = |connector, frames| Drew {
        connector,
        frames,
        locked: 0,
        bared: 0,
        shows_lock: false,
        pictures: 2,
        padlock: false,
        helps: false,
    };
    let before = [screen(35, 40), screen(37, 9)];
    assert_eq!(kept_drawing(&before, &before), None);
    assert_eq!(
        kept_drawing(&before, &[screen(35, 42), screen(37, 10)]),
        None
    );
    assert_eq!(
        kept_drawing(&before, &[screen(35, 40), screen(37, 129)]).as_deref(),
        Some("the screen of connector 37 was drawn 120 times in 2 s while nothing on it changed")
    );
    assert!(kept_drawing(&before, &[screen(39, 3)]).is_some());
    assert!(kept_drawing(&before, &[]).is_some());
    let bare = Drew {
        pictures: 0,
        ..screen(35, 40)
    };
    assert!(kept_drawing(&[bare], &[bare]).is_some());
}

#[test]
fn a_small_change_must_draw_a_small_part_of_the_screen_and_often() {
    let status = |frames: u64, whole: &str| {
        parts(&format!(
            "smoothness: how even\n  place 1: 7 refreshes\n  place 1: {frames} frames drawn, as much as {whole} whole ones, 20 % of the screen in each on average\n  work of 8 ms"
        ))
    };
    let before = status(100, "90.00");
    assert_eq!(
        before,
        [Part {
            place: 1,
            frames: 100,
            whole: 90.0
        }]
    );
    assert_eq!(drew_too_much(&before, &status(200, "94.00")), None);
    assert_eq!(
        drew_too_much(&before, &status(200, "190.00")).as_deref(),
        Some("100 % of the screen was drawn for each step of a small square")
    );
    assert_eq!(
        drew_too_much(&status(200, "38.20"), &status(220, "43.80")).as_deref(),
        Some("28 % of the screen was drawn for each step of a small square")
    );
    assert_eq!(
        drew_too_much(&before, &status(110, "91.00")).as_deref(),
        Some("the screen was drawn only 10 times in 2 s while a square moved on it")
    );
    assert!(drew_too_much(&before, &[]).is_some());
    assert!(drew_too_much(&before, &before).is_some());
}

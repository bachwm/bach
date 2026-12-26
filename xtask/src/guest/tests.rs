#[test]
fn a_flip_counts_only_when_the_named_monitor_shows_it_and_keeps_it() {
    let listed = |first: &str, second: &str, from: &str| {
        format!(
            "monitor 3@0f \"A\": 1024x768, scale 1, upright, flipped {first}, at 0,0\n  \
                 flipped \"yes\" ({from})\nmonitor 5@0f \"B\": 1024x768, scale 1, upright, \
                 flipped {second}, at 1024,0\n  scale \"1\" (guess)\nlocked: no\non trial: no\n"
        )
    };
    let good = listed("yes", "no", "kept");
    assert!(flip_shown_and_kept(&good, "3@0f", "yes"));
    assert!(!flip_shown_and_kept(&good, "3@0f", "no"));
    assert!(!flip_shown_and_kept(&good, "5@0f", "yes"));
    assert!(!flip_shown_and_kept(
        &listed("no", "yes", "kept"),
        "3@0f",
        "yes"
    ));
    assert!(!flip_shown_and_kept(
        &listed("no", "yes", "kept"),
        "5@0f",
        "yes"
    ));
    assert!(!flip_shown_and_kept(
        &listed("yes", "no", "trial"),
        "3@0f",
        "yes"
    ));
    assert!(!flip_shown_and_kept(
        &good.replace("trial: no", "trial: yes"),
        "3@0f",
        "yes"
    ));
    assert_eq!(listed_and_plugged(&good), ["3@0f", "5@0f"]);
}

#[test]
fn the_guest_runs_exactly_one_part_it_is_told() {
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    for part in Part::ALL {
        assert_eq!(Part::read(&words(&[part.word()])), Ok(part));
        assert_eq!(Part::read(&words(&[FIRST_PROBLEM, part.word()])), Ok(part));
    }
    assert_eq!(Part::read(&words(&[ANNOUNCED])), Ok(Part::Announced));
    assert!(Part::read(&words(&[])).is_err());
    assert!(Part::read(&words(&[FIRST_PROBLEM])).is_err());
    assert_eq!(restarts(&words(&["--restarts"])), FEW_RESTARTS);
    assert_eq!(
        restarts(&words(&["--restarts", THOUSAND_RESTARTS])),
        MANY_RESTARTS
    );
    assert!(Part::read(&words(&["--plugging", "--sleep"])).is_err());
    let mut seen: Vec<&str> = Part::ALL.iter().map(|part| part.word()).collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), Part::ALL.len());
}

use super::*;

#[test]
fn a_run_that_goes_on_from_memory_keeps_its_part_and_whether_a_bug_is_planted() {
    for (part, bach) in [
        (Part::Sleep, BACH_IN_MEMORY),
        (Part::Announced, BACH_IN_MEMORY),
        (Part::Login, login::BACH_IN_MEMORY),
    ] {
        for planted in [false, true] {
            let told = words_after_the_sleep(part, planted);
            let words: Vec<String> = told.iter().map(ToString::to_string).collect();
            assert_eq!(told[..2], ["vm-guest", bach]);
            assert_eq!(Part::read(&words[2..]), Ok(part));
            assert_eq!(words[2..].iter().any(|word| word == FIRST_PROBLEM), planted);
        }
    }
}

#[test]
fn the_guest_keeps_no_more_keys_of_the_lock_program_than_it_can_want() {
    let mut said = Said::default();
    said.take("wayland-lock: key 194 down");
    assert!(!said.tried);
    said.take("wayland-lock: key 194 up");
    assert!(said.tried);
    assert!(said.keys.is_empty());
    for line in chord(&["29", "56", "42", "19"]) {
        said.take(&format!("wayland-lock: key {line}"));
    }
    said.take("wayland-lock: key 194 up");
    assert_eq!(
        whole(&["29", "56", "42", "19"], &said.keys, "pressed"),
        Ok(())
    );
    for _ in 0..1_000 {
        said.take("wayland-lock: key 30 down");
        said.take(locker::LOCKED);
    }
    assert_eq!(said.keys.len(), MOST_KEYS);
    assert_eq!(said.lines, [locker::LOCKED]);
    assert!(whole(&["29", "56", "42", "19"], &said.keys, "pressed").is_err());
}

#[test]
fn a_png_tells_its_size_in_its_first_chunk() {
    let mut bytes = PNG_SIGNATURE.to_vec();
    bytes.extend([0, 0, 0, 13]);
    bytes.extend(b"IHDR");
    bytes.extend(1024_u32.to_be_bytes());
    bytes.extend(768_u32.to_be_bytes());
    assert_eq!(png_size(&bytes), Some((1024, 768)));
    assert_eq!(png_size(&bytes[..20]), None);
    let mut other = bytes.clone();
    other[0] = 0;
    assert_eq!(png_size(&other), None);
    let mut chunk = bytes;
    chunk[12] = b'X';
    assert_eq!(png_size(&chunk), None);
}

const LOCKED_STATUS: &str = "bach status\nsession: active\nlock: locked by its lock program\nscreens lit: 2\n  connector 35 on CRTC 33: 1024x768, place 1, 40 frames, 12 of them locked, 3 lock pictures\n  connector 37 on CRTC 34: 1024x768, place 2, 9 frames, 9 of them locked, 3 lock pictures\nwayland: wayland-1, 2 clients\n";

#[test]
fn what_each_screen_drew_while_locked_is_read_from_the_status() {
    assert_eq!(
        drew(LOCKED_STATUS),
        vec![
            Drew {
                connector: 35,
                frames: 40,
                locked: 12,
                bared: 0,
                shows_lock: true,
                pictures: 3,
                padlock: false,
                helps: false,
            },
            Drew {
                connector: 37,
                frames: 9,
                locked: 9,
                bared: 0,
                shows_lock: true,
                pictures: 3,
                padlock: false,
                helps: false,
            },
        ]
    );
    assert_eq!(
        drew("  connector 35 on CRTC 33: 1024x768, place 1, 40 frames, 2 app pictures\n"),
        vec![Drew {
            connector: 35,
            frames: 40,
            locked: 0,
            bared: 0,
            shows_lock: false,
            pictures: 2,
            padlock: false,
            helps: false,
        }]
    );
    assert_eq!(
        drew(
            "  connector 35 on CRTC 33: 1024x768, place 1, 40 frames, 12 of them locked, 2 locked with app pictures, 1 lock pictures\n"
        ),
        vec![Drew {
            connector: 35,
            frames: 40,
            locked: 12,
            bared: 2,
            shows_lock: true,
            pictures: 1,
            padlock: false,
            helps: false,
        }]
    );
    assert_eq!(
            drew(
                "  connector 35 on CRTC 33: 1024x768, place 1, 40 frames, 12 of them locked, 0 lock pictures, padlock shown\n"
            )
            .first()
            .map(|screen| (screen.pictures, screen.shows_lock, screen.padlock, screen.helps)),
            Some((0, true, true, false))
        );
    assert!(pictures_drawn(LOCKED_STATUS).is_empty());
}

#[test]
fn the_lock_is_shown_only_when_every_lit_screen_last_drew_locked() {
    assert_eq!(lock_unshown(LOCKED_STATUS, LOCK_HELD, 2, 3, &[]), None);
    assert!(lock_unshown(LOCKED_STATUS, LOCK_GONE, 2, 3, &[]).is_some());
    assert!(lock_unshown(LOCKED_STATUS, LOCK_HELD, 1, 3, &[]).is_some());
    assert!(lock_unshown(LOCKED_STATUS, LOCK_HELD, 2, 4, &[]).is_some());
    assert!(lock_unshown(LOCKED_STATUS, LOCK_HELD, 2, 2, &[]).is_some());
    let open = LOCKED_STATUS.replace("3 lock pictures", "3 app pictures");
    assert!(lock_unshown(&open, LOCK_HELD, 2, 3, &[]).is_some());
    let unseen = LOCKED_STATUS.replace("9 frames, 9 of them locked", "0 frames");
    assert!(lock_unshown(&unseen, LOCK_HELD, 2, 3, &[]).is_some());
    let bared = LOCKED_STATUS.replace(
        "9 of them locked, 3 lock",
        "9 of them locked, 1 locked with app pictures, 3 lock",
    );
    assert!(
        lock_unshown(&bared, LOCK_HELD, 2, 3, &[])
            .is_some_and(|problem| problem.contains("locked with app pictures"))
    );
}

#[test]
fn a_lock_whose_program_went_away_is_shown_only_by_a_fresh_frame_without_its_pictures() {
    let gone = LOCKED_STATUS.replace(LOCK_HELD, LOCK_GONE);
    assert!(gone.contains(LOCK_GONE), "{gone}");
    let since = drew(LOCKED_STATUS);
    let stale = lock_unshown(&gone, LOCK_GONE, 2, 0, &since);
    assert!(stale.is_some());
    let later = gone
        .replace(
            "40 frames, 12 of them locked",
            "41 frames, 13 of them locked",
        )
        .replace("9 frames, 9 of them locked", "10 frames, 10 of them locked");
    assert!(lock_unshown(&later, LOCK_GONE, 2, 0, &since).is_some());
    let empty = later.replace(
        "3 lock pictures",
        "0 lock pictures, padlock shown with help",
    );
    assert_eq!(lock_unshown(&empty, LOCK_GONE, 2, 0, &since), None);
    let black = later.replace("3 lock pictures", "0 lock pictures");
    assert!(
        lock_unshown(&black, LOCK_GONE, 2, 0, &since)
            .is_some_and(|problem| problem.contains("shows no padlock"))
    );
    let silent = later.replace("3 lock pictures", "0 lock pictures, padlock shown");
    assert!(
        lock_unshown(&silent, LOCK_GONE, 2, 0, &since)
            .is_some_and(|problem| problem.contains("does not say under its padlock"))
    );
    let over = LOCKED_STATUS.replace("3 lock pictures", "3 lock pictures, padlock shown");
    assert!(
        lock_unshown(&over, LOCK_HELD, 2, 3, &[])
            .is_some_and(|problem| problem.contains("shows a padlock"))
    );
    let rests = LOCKED_STATUS.replace("40 frames, 12 of them", "41 frames, 13 of them");
    assert_eq!(lock_unshown(&rests, LOCK_HELD, 2, 3, &since), None);
    let opened = later.replace(
        "10 frames, 10 of them locked",
        "10 frames, 9 of them locked",
    );
    let empty_but_opened = opened.replace(
        "3 lock pictures",
        "0 lock pictures, padlock shown with help",
    );
    assert!(
        lock_unshown(&empty_but_opened, LOCK_GONE, 2, 0, &since)
            .is_some_and(|problem| problem.contains("[37]"))
    );
    let plugged = format!(
            "{empty}  connector 39 on CRTC 38: 1024x768, place 3, 5 frames, 4 of them locked, 0 lock pictures, padlock shown with help\n"
        )
        .replace("screens lit: 2", "screens lit: 3");
    assert!(
        lock_unshown(&plugged, LOCK_GONE, 3, 0, &since)
            .is_some_and(|problem| problem.contains("[39]"))
    );
    let one_stale = gone
        .replace(
            "40 frames, 12 of them locked",
            "41 frames, 13 of them locked",
        )
        .replace(
            "3 lock pictures",
            "0 lock pictures, padlock shown with help",
        );
    assert!(
        lock_unshown(&one_stale, LOCK_GONE, 2, 0, &since)
            .is_some_and(|problem| problem.contains("connector 37"))
    );
}

#[test]
fn a_frame_drawn_unlocked_after_the_lock_is_found() {
    let screen = |connector, frames, locked| Drew {
        connector,
        frames,
        locked,
        bared: 0,
        shows_lock: true,
        pictures: 3,
        padlock: false,
        helps: false,
    };
    let before = [screen(35, 40, 12), screen(37, 9, 9)];
    assert!(desktop_shown(&before, &[screen(35, 50, 22), screen(37, 20, 20)]).is_empty());
    assert_eq!(
        desktop_shown(&before, &[screen(35, 50, 21), screen(37, 20, 20)]),
        vec![35]
    );
    assert_eq!(
        desktop_shown(&before, &[screen(35, 50, 22), screen(39, 3, 2)]),
        vec![39]
    );
    assert!(desktop_shown(&before, &[screen(39, 3, 3)]).is_empty());
}

#[test]
fn a_screen_lit_after_a_locked_sleep_must_have_drawn_every_frame_locked() {
    let screen = |frames, locked| Drew {
        connector: 35,
        frames,
        locked,
        bared: 0,
        shows_lock: true,
        pictures: 3,
        padlock: false,
        helps: false,
    };
    assert_eq!(unlocked_since_lit(&[screen(4, 4)]), None);
    assert!(
        unlocked_since_lit(&[screen(4, 3)])
            .is_some_and(|problem| problem.contains("4 frames") && problem.contains("only 3"))
    );
    assert!(unlocked_since_lit(&[]).is_some());
}

#[test]
fn the_app_pictures_loaded_are_read() {
    let told = "smoothness:\n  work of 8 ms or longer: none\n  app pictures loaded for drawing: 412, 33 MB\n";
    assert_eq!(pictures_loaded(told), Ok(412));
    assert!(pictures_loaded("screens lit: 0\n").is_err());
}

#[test]
fn a_picture_may_not_be_loaded_again_while_both_screens_draw() {
    let told = |frames: [u64; 2], loaded: u64| {
        let screens = [(33, 1, frames[0]), (34, 2, frames[1])].map(|(connector, place, frames)| {
                format!("  connector {connector} on CRTC 40: 1024x768, place {place}, {frames} frames, 1 app pictures\n")
            });
        format!(
            "{}smoothness:\n  {LOADED}{loaded}, 1 MB\n",
            screens.concat()
        )
    };
    let without = told([40, 30], 7);
    let once = told([100, 90], 8);
    assert_eq!(loaded_once([&without, &once, &told([160, 150], 8)]), Ok(()));
    for counted in [[8, 9], [9, 9], [8, 7], [7, 7]] {
        let both = [told([100, 90], counted[0]), told([160, 150], counted[1])];
        let wrong = loaded_once([&without, &both[0], &both[1]]).unwrap_err();
        assert_eq!(
            wrong,
            format!(
                "bach loaded the picture of a bar that never changed not once: 8 pictures were expected, and {counted:?} counted when the bar was there and a second later"
            )
        );
    }
    for stands_still in [[160, 90], [100, 150]] {
        let still = loaded_once([&without, &once, &told(stands_still, 8)]).unwrap_err();
        assert!(still.starts_with("both screens had to draw while the bar was watched: "));
    }
}

#[test]
fn the_app_pictures_of_every_lit_screen_are_read() {
    let two = "screens lit: 2\n  connector 35 on CRTC 33: 1024x768, place 1, 90 frames, 0 app pictures\n  connector 38 on CRTC 36: 1024x768, place 2, 88 frames, 1 app pictures\nwayland: wayland-1, 1 clients\n";
    assert_eq!(pictures_drawn(two), vec![0, 1]);
    let none =
        "screens lit: 1\n  connector 35 on CRTC 33: 1024x768, place 1, 90 frames, 0 app pictures\n";
    assert_eq!(pictures_drawn(none), vec![0]);
    assert_eq!(pictures_drawn("screens lit: 0\n"), Vec::<u64>::new());
}

#[test]
fn a_blob_count_is_taken_only_from_a_probe_that_finished_and_printed_a_number() {
    assert_eq!(counted(true, "7\n", ""), Ok(7));
    let failed = counted(
        false,
        "7\n",
        "Traceback (most recent call last):\nOSError: [Errno 25] Inappropriate ioctl for device\n",
    );
    assert!(failed.is_err_and(|problem| problem.ends_with("Inappropriate ioctl for device")));
    assert!(counted(true, "", "").is_err());
    assert!(counted(true, "seven", "").is_err());
}

#[test]
fn a_main_loop_that_stood_still_must_be_noticed_named_and_said_to_turn_again() {
    let good = "bach: the main loop has not turned for 1.0 s while asking the seat\nbach: the main loop has not turned for 2.0 s while asking the seat\nbach: the main loop turns again; it stood still for about 3.0 s\n";
    assert_eq!(stood_still(good), Vec::<String>::new());
    assert_eq!(
        stood_still("bach: listening\n"),
        [STALL_UNSEEN, STALL_UNENDED]
    );
    let unnamed = good.replace("while asking the seat", "between two pieces of work");
    assert_eq!(stood_still(&unnamed), [STALL_UNNAMED]);
    let unended = good.replace("turns again", "is still");
    assert_eq!(stood_still(&unended), [STALL_UNENDED]);
    let elsewhere =
        format!("bach: the main loop has not turned for 1.0 s while setting a screen up\n{good}");
    assert_eq!(stood_still(&elsewhere), Vec::<String>::new());
    let gone = "bach: the graphics card at /dev/dri/card0 is gone; going on without screens\n";
    let earlier = format!("{good}{gone}bach: driving the graphics card at /dev/dri/card0\n");
    assert_eq!(stood_still(&earlier), [STALL_UNSEEN, STALL_UNENDED]);
    let ended_before = format!(
        "bach: the main loop has not turned for 1.0 s while setting a screen up\nbach: the main loop turns again; it stood still for about 1.2 s\n{gone}bach: the main loop has not turned for 1.0 s while asking the seat\n"
    );
    assert_eq!(stood_still(&ended_before), [STALL_UNENDED]);
    let ended_too_soon = format!(
        "{gone}bach: the main loop has not turned for 1.0 s while setting a screen up\nbach: the main loop turns again; it stood still for about 1.2 s\nbach: the main loop has not turned for 1.0 s while asking the seat\n"
    );
    assert_eq!(stood_still(&ended_too_soon), [STALL_UNENDED]);
    assert_eq!(
        stood_still(&format!("{earlier}{good}")),
        Vec::<String>::new()
    );
}

#[test]
fn the_last_steps_of_the_first_run_take_the_card_away_and_bring_it_back_past_a_deaf_seat() {
    let last: Vec<&[Move]> = STEPS.iter().rev().take(2).map(|step| step.moves).collect();
    assert!(last[1] == [Move::CardGone]);
    assert!(last[0] == [Move::SeatDeaf, Move::CardBack, Move::SeatHears]);
}

#[test]
fn an_answer_of_bachctl_counts_only_when_it_is_the_whole_line_that_was_wanted() {
    assert_eq!(
        answered_with("screens off", SWITCHED_OFF, SWITCHED_OFF),
        Ok(())
    );
    let wrong = answered_with("screens off", OFF_ALREADY, SWITCHED_OFF);
    assert!(wrong.is_err_and(|problem| {
        problem.starts_with("bachctl screens off said \"the screens were asked off already")
    }));
    assert!(answered_with("screens on", "", SWITCHED_ON).is_err());
}

#[test]
fn every_problem_of_a_failure_reaches_the_line_the_planter_reads() {
    let problem = "bachctl status did not answer in time; it said:\nscreens: lit\nmonitors: 2; bach kept the rights of an administrator";
    let report = format!(
        "vm-guest: a step\n{}\nmore output\n",
        told(&Err(problem.to_string()))
    );
    let failed = outcome(&report).unwrap_err();
    assert!(failed.contains("did not answer in time"), "{failed}");
    assert!(
        failed.contains("bach kept the rights of an administrator"),
        "{failed}"
    );
    assert_eq!(outcome(&format!("{}\n", told(&Ok(())))), Ok(()));
}

#[test]
fn a_test_that_plants_a_bug_stops_at_the_first_run_that_finds_a_problem() {
    let found = ["one".to_string(), "two".to_string()];
    assert_eq!(enough(true, &found), Err("one; two".to_string()));
    assert_eq!(enough(true, &[]), Ok(()));
    assert_eq!(enough(false, &found), Ok(()));
    assert_eq!(enough(false, &[]), Ok(()));
}

#[test]
fn blobs_pile_up_only_when_the_same_screens_hold_more_than_before() {
    let held = vec![
        ("[2] lit of [false, false, true]".to_string(), 7),
        ("[] lit of [false, false, false]".to_string(), 6),
    ];
    assert_eq!(
        piled_up(&held, "[2] lit of [false, false, true]", 9),
        Some(2)
    );
    assert_eq!(piled_up(&held, "[2] lit of [false, false, true]", 7), None);
    assert_eq!(piled_up(&held, "[2] lit of [false, false, true]", 6), None);
    assert_eq!(
        piled_up(&held, "[] lit of [false, false, false]", 7),
        Some(1)
    );
    assert_eq!(piled_up(&held, "[0] lit of [true, false, false]", 40), None);
    assert_eq!(piled_up(&[], "[2] lit of [false, false, true]", 9), None);
}

#[test]
fn the_status_must_hold_every_wanted_line() {
    let status = "bach status\ngraphics card: none; waiting for one\nscreens lit: 0\n";
    assert!(
        unsaid(
            status,
            &["graphics card: none; waiting for one\n", "screens lit: 0\n"]
        )
        .is_empty()
    );
    assert_eq!(
        unsaid(status, &["screens lit: 1\n"]),
        vec!["screens lit: 1\n"]
    );
}

#[test]
fn the_black_box_is_judged_by_its_header_and_what_it_must_hold() {
    let whole = "bach-blackbox 1\n1 0 start bach --tty #00000000\n2 0 settings Settings { grace_period_ms: None } from BuiltIn; 0 remembered sets of screens #00000000\n9 50 event CardReplaced #00000000\n10 51 remark the graphics card at /dev/dri/card0 is gone #00000000\n2 1 model Model { paused: false } #00000000\n3 2 power screens off: asked by bachctl #00000000\n4 3 power screens on: asked by bachctl #00000000\n";
    assert!(unrecorded(whole).is_empty(), "{:?}", unrecorded(whole));
    let never_off = whole.replace("screens off: asked", "screens off: wished");
    assert_eq!(
        unrecorded(&never_off),
        vec!["the black box has no record of the screens being asked off"]
    );
    let headless = whole.replacen("bach-blackbox 1\n", "", 1);
    assert_eq!(unrecorded(&headless).len(), 1);
    let without_card = whole.replace("CardReplaced", "Hotplug");
    assert_eq!(
        unrecorded(&without_card),
        vec!["the black box has no record of the graphics card being replaced"]
    );
    let without_settings = whole.replace(" settings Settings", " remark Settings");
    assert_eq!(
        unrecorded(&without_settings),
        vec!["the black box does not say which settings bach used"]
    );
}

fn app(script: &str) -> App {
    let child = Command::new("sh")
        .args(["-c", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    App::around(child)
}

#[test]
fn an_app_that_stopped_by_itself_fails_the_run_at_the_end() {
    let mut app = app("exit 1");
    while !app.gone().unwrap() {
        sleep(POLL);
    }
    assert!(app.stop().is_err());
}

#[test]
fn an_app_still_running_at_the_end_is_stopped_and_passes() {
    let app = app("exec sleep 30");
    assert_eq!(app.stop(), Ok(()));
}

#[test]
fn an_app_s_window_must_be_answered_with_the_room_of_a_lit_screen() {
    let mut probe = app("echo 'wayland-probe: a window, room 1024x768'; exec sleep 30");
    assert_eq!(probe.window_answered(), Ok(()));
    let mut probe = app("echo 'wayland-probe: a window, room 1280x720'; exec sleep 30");
    assert_eq!(
        probe.window_answered().unwrap_err(),
        "the Wayland client's window was told a room of 1280x720, not the 1024x768 of a lit screen"
    );
    let mut probe = app("exec sleep 30");
    assert_eq!(
        probe.window_answered().unwrap_err(),
        "the Wayland client's window got no answer for 3 s"
    );
    let mut probe = app("exit 1");
    assert_eq!(
        probe.window_answered().unwrap_err(),
        "the Wayland client lost bach before its window was answered"
    );
    let mut probe = app("sleep 3.3; echo 'wayland-probe: a window, room 1024x768'; exec sleep 30");
    sleep(Duration::from_millis(3600));
    assert_eq!(
        probe.window_answered().unwrap_err(),
        "the Wayland client's window got no answer for 3 s"
    );
    let mut probe = app(
        "echo 'wayland-probe: a window, room 1280x720'; sleep 0.5; echo 'wayland-probe: a window, room 1024x768'; exec sleep 30",
    );
    assert_eq!(probe.window_answered(), Ok(()));
}

#[test]
fn an_app_must_be_told_the_outputs_that_are_lit() {
    let mut probe = app(
        "echo 'wayland-probe: outputs none'; echo 'wayland-probe: outputs Virtual-1 1024x768'; exec sleep 30",
    );
    assert_eq!(probe.outputs_told("Virtual-1 1024x768"), Ok(()));
    let mut probe = app("echo 'wayland-probe: outputs none'; exec sleep 30");
    assert_eq!(
        probe.outputs_told("Virtual-1 1024x768").unwrap_err(),
        "the Wayland client was told the outputs none, not Virtual-1 1024x768"
    );
    let mut probe = app("exit 1");
    assert_eq!(
        probe.outputs_told("Virtual-1 1024x768").unwrap_err(),
        "the Wayland client was told the outputs nothing, not Virtual-1 1024x768"
    );
}

#[test]
fn an_app_s_window_must_be_told_the_room_of_its_screen_when_that_changes() {
    let mut probe = app(
        "echo 'wayland-probe: a window, room 1024x768'; read go; echo 'wayland-probe: a window, room 800x600'; exec sleep 30",
    );
    assert_eq!(probe.window_answered(), Ok(()));
    let changed = Instant::now();
    writeln!(probe.asks.as_mut().unwrap()).unwrap();
    assert_eq!(
        probe.window_told((800, 600), "of the screen in its trial mode", changed),
        Ok(())
    );
    let mut probe = app("echo 'wayland-probe: a window, room 1024x768'; exec sleep 30");
    assert_eq!(probe.window_answered(), Ok(()));
    let changed = Instant::now();
    assert_eq!(
        probe
            .window_told((800, 600), "of the screen in its trial mode", changed)
            .unwrap_err(),
        "the Wayland client's window was told a room of 1024x768, not the 800x600 of the screen in its trial mode"
    );
}

#[test]
fn an_app_on_a_lit_screen_must_draw_often_and_an_unseen_one_must_not() {
    let answers = "while read word n; do echo \"wayland-probe: checkpoint $n\"; done";
    let mut often = app(&format!(
        "exec 3<&0; {answers} <&3 & i=0; while :; do i=$((i+5)); echo \"wayland-probe: frames $i\"; sleep 0.05; done"
    ));
    assert_eq!(often.paced_by_a_screen(), Ok(()));
    let told = often.rests_while_unseen().unwrap_err();
    let wanted = "with every screen off the Wayland client was asked to draw ";
    assert!(told.starts_with(wanted), "{told}");
    let mut rare = app(answers);
    assert_eq!(rare.rests_while_unseen(), Ok(()));
    let mut frozen = app("exec sleep 30");
    assert_eq!(
        frozen.rests_while_unseen().unwrap_err(),
        "the Wayland client got no frame callback for 3 s after every screen was switched off"
    );
    let mut gone = app("exit 1");
    assert_eq!(
        gone.paced_by_a_screen().unwrap_err(),
        "the Wayland client lost bach while its frames were counted"
    );
}

#[test]
fn a_stretch_that_took_longer_asks_for_more_frames() {
    assert_eq!(least_in(Duration::from_secs(1)), 20);
    assert_eq!(least_in(Duration::from_millis(1_001)), 21);
    assert_eq!(least_in(Duration::from_millis(2_500)), 50);
}

#[test]
fn an_app_gone_before_a_checkpoint_is_lost_at_that_step() {
    let mut app = app("exit 1");
    while !app.gone().unwrap() {
        sleep(POLL);
    }
    let lost = app.answered("every screen is unplugged").unwrap_err();
    assert_eq!(
        lost,
        "the Wayland client lost bach when every screen is unplugged"
    );
}

const STATE: &str = "plane[31]: plane-0\n\tcrtc=crtc-0\n\tfb=60\ncrtc[45]: crtc-0\n\tenable=1\n\tactive=1\ncrtc[46]: crtc-1\n\tenable=0\n\tactive=0\nconnector[50]: Virtual-1\n\tcrtc=(null)\nconnector[51]: Virtual-2\n\tcrtc=crtc-0\n";

#[test]
fn the_kernel_state_is_read_per_crtc_and_connector() {
    let state = parse_state(STATE);
    assert_eq!(
        state.crtcs,
        vec![("crtc-0".to_string(), true), ("crtc-1".to_string(), false)]
    );
    assert_eq!(
        state.connectors,
        vec![
            ("Virtual-1".to_string(), None),
            ("Virtual-2".to_string(), Some("crtc-0".to_string()))
        ]
    );
    assert_eq!(lit(&state), Ok(vec!["Virtual-2".to_string()]));
}

#[test]
fn the_files_a_program_needs_are_read_from_what_ldd_prints() {
    let debian = "\tlinux-vdso.so.1 (0x00007ffc5a3f2000)\n\tlibseat.so.1 => /lib/x86_64-linux-gnu/libseat.so.1 (0x00007f1a2b000000)\n\tlibc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x00007f1a2ae00000)\n\t/lib64/ld-linux-x86-64.so.2 (0x00007f1a2b400000)\n";
    let path = PathBuf::from;
    assert_eq!(
        needed(debian),
        Ok(vec![
            (
                path("/lib/x86_64-linux-gnu/libseat.so.1"),
                path("/lib/x86_64-linux-gnu/libseat.so.1")
            ),
            (
                path("/lib/x86_64-linux-gnu/libc.so.6"),
                path("/lib/x86_64-linux-gnu/libc.so.6")
            ),
            (
                path("/lib64/ld-linux-x86-64.so.2"),
                path("/lib64/ld-linux-x86-64.so.2")
            ),
        ])
    );
    let arch = "\tlibc.so.6 => /usr/lib/libc.so.6 (0x00007f0000000000)\n\t/lib64/ld-linux-x86-64.so.2 => /usr/lib64/ld-linux-x86-64.so.2 (0x00007f0000400000)\n";
    assert_eq!(
        needed(arch),
        Ok(vec![
            (path("/usr/lib/libc.so.6"), path("/usr/lib/libc.so.6")),
            (
                path("/lib64/ld-linux-x86-64.so.2"),
                path("/usr/lib64/ld-linux-x86-64.so.2")
            ),
        ])
    );
    assert_eq!(needed("\tnot a dynamic executable\n"), Ok(Vec::new()));
    assert!(needed("\tlibseat.so.1 => not found\n").is_err());
}

#[test]
fn the_verdict_is_read_from_what_the_guest_reported() {
    assert_eq!(
        outcome("vm-guest: the VM slept\r\nvm-guest: passed\r\n"),
        Ok(())
    );
    assert_eq!(
        outcome("vm-guest: failed: no screen\nvm-guest: passed\n"),
        Err("vm-guest: failed: no screen".to_string())
    );
    assert!(outcome("bach| vm-guest: passed\n").is_err());
    assert!(outcome("vm-guest: the VM slept for 5.0 seconds\n").is_err());
    assert!(outcome("").is_err());
}

#[test]
fn the_rights_of_an_administrator_are_read_from_what_the_kernel_shows() {
    let root = "Name:\tbach\nCapPrm:\t000001ffffffffff\nCapEff:\t000001ffffffffff\n";
    let less = "Name:\tbach\nCapPrm:\t000001ffffdfffff\nCapEff:\t000001ffffdfffff\n";
    let asleep = "Name:\tbach\nCapPrm:\t000001ffffffffff\nCapEff:\t000001ffffdfffff\n";
    let user = "Name:\tbach\nCapPrm:\t0000000000000000\nCapEff:\t0000000000000000\n";
    assert_eq!(administers(root), Some(true));
    assert_eq!(administers(less), Some(false));
    assert_eq!(administers(asleep), Some(true));
    assert_eq!(administers(user), Some(false));
    assert_eq!(administers("Name:\tbach\n"), None);
    assert_eq!(administers("CapPrm:\tnothing\nCapEff:\t0\n"), None);
}

#[test]
fn the_state_of_a_thread_is_read_after_its_name_whatever_the_name_holds() {
    assert_eq!(state("211 (bach) T 1 211 211 0 -1 4194560"), Some('T'));
    assert_eq!(state("212 (bach) scan) S 1 211"), Some('S'));
    assert_eq!(state("213 (a) T (b) R 1"), Some('R'));
    assert_eq!(state("214 (bach)"), None);
    assert_eq!(state("nothing"), None);
}

#[test]
fn the_kernel_s_list_of_clients_shows_whether_anyone_owns_the_display() {
    let titles = "             command  tgid dev master a   uid      magic                                                             name                   id\n";
    let owner = "               seatd   211   0   y    y     0          0                                                          <unset>                    4\n";
    let other = "               seatd   211   0   n    y     0          0                                                          <unset>                    4\n";
    assert_eq!(mastered(&format!("{titles}{owner}")), Some(true));
    assert_eq!(mastered(&format!("{titles}{other}")), Some(false));
    assert_eq!(mastered(&format!("{titles}{other}{owner}")), Some(true));
    assert_eq!(mastered(titles), Some(false));
    assert_eq!(mastered(""), None);
    assert_eq!(mastered("command tgid dev\n"), None);
}

#[test]
fn a_record_of_the_kernel_is_told_in_one_line_with_its_time() {
    assert_eq!(
        kernel_line("3,1139,20123456,-;[drm] flip_done timed out\n SUBSYSTEM=platform\n"),
        Some("[20.123456] [drm] flip_done timed out".to_string())
    );
    assert_eq!(
        kernel_line("6,1,42,-;a; b\n"),
        Some("[0.000042] a; b".to_string())
    );
    assert_eq!(kernel_line("no record"), None);
    assert_eq!(kernel_line("6,1,soon,-;text\n"), None);
}

#[test]
fn only_the_last_lines_are_told_and_none_is_told_whole_when_it_is_long() {
    let numbers: Vec<String> = (1..=100).map(|number| number.to_string()).collect();
    let told = last_lines(numbers.iter().map(String::as_str));
    assert_eq!(told.len(), LAST_LINES);
    assert_eq!(told.first().map(String::as_str), Some("61"));
    assert_eq!(told.last().map(String::as_str), Some("100"));
    let long = "ü".repeat(LINE_TOLD + 1);
    assert_eq!(
        last_lines([long.as_str()].into_iter()),
        ["ü".repeat(LINE_TOLD)]
    );
}

#[test]
fn the_time_asleep_is_the_uptime_that_passed_less_the_time_awake() {
    let ms = Duration::from_millis;
    assert_eq!(uptime("16.21 3.05\n"), Some(ms(16_210)));
    assert_eq!(uptime("soon\n"), None);
    assert_eq!(uptime(""), None);
    assert_eq!(asleep(ms(10_200), ms(16_210), ms(560)), ms(5_450));
    assert_eq!(asleep(ms(10_200), ms(10_700), ms(560)), ms(0));
    assert_eq!(asleep(ms(10_200), ms(9_000), ms(0)), ms(0));
}

#[test]
fn a_sleep_bach_did_not_notice_or_did_not_recover_from_is_a_failure() {
    let good = "bach: the machine slept without a notice from logind\nbach: the session is locked: the machine slept\nbach: stopped cleanly by the time limit; screens lit since the start: 2; frames per screen now: 1163; stalled screens: 0; display errors: 0\n";
    assert!(unwoken(true, good).is_empty());
    let unnoticed = good.replace("without a notice", "with a notice");
    assert_eq!(unwoken(true, &unnoticed).len(), 1);
    let once = good.replace("the start: 2;", "the start: 1;");
    assert_eq!(unwoken(true, &once).len(), 1);
    let often = good.replace("the start: 2;", "the start: 21;");
    assert_eq!(unwoken(true, &often).len(), 1);
    let open = good.replace("is locked: the machine slept", "is locked: somebody asked");
    assert_eq!(unwoken(true, &open).len(), 1);
    assert_eq!(unwoken(true, "").len(), 3);
    assert!(unwoken(false, "").is_empty());
}

#[test]
fn only_a_change_the_card_reported_counts_as_heard() {
    let recording = "bach-blackbox 1\n1 0 start bach --tty #00000000\n2 10 udev the card being driven says its monitors changed #00000000\n3 10 event Hotplug #00000000\n4 900 event Hotplug #00000000\n5 950 remark udev #00000000\n6 990 udev the card being driven says its monitors changed #00000000\n";
    assert_eq!(heard_changes(recording), 2);
    assert_eq!(heard_changes("bach-blackbox 1\n2 10 udev the card"), 0);
    assert_eq!(
        heard_changes("bach-blackbox 1\n3 10 event Hotplug #00000000\n"),
        0
    );
}

#[test]
fn an_announced_sleep_must_be_heard_as_one_and_end_with_the_screen_that_stayed_lit_afresh() {
    let good = "bach: listening to logind for sleep and wake-up\nbach: the session is locked: the machine goes to sleep\nbach: stopped cleanly by the time limit; screens lit since the start: 3; frames per screen now: 800; stalled screens: 0; display errors: 0\n";
    assert!(unheard(good).is_empty());
    assert_eq!(
        unheard(&good.replace("listening to", "looking for")).len(),
        1
    );
    assert_eq!(unheard(&good.replace("goes to sleep", "slept")).len(), 1);
    assert_eq!(
        unheard(&good.replace("the start: 3;", "the start: 2;")).len(),
        1
    );
    assert_eq!(
        unheard(&good.replace("the start: 3;", "the start: 4;")).len(),
        1
    );
    for (remark, problem) in UNEXPECTED {
        assert_eq!(
            unheard(&format!("{good}bach: {remark}\n")),
            vec![problem.to_string()]
        );
    }
    assert_eq!(unheard("").len(), 3);
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| name.to_string()).collect()
}

#[test]
fn the_right_number_of_wrong_screens_is_a_failure() {
    let state = parse_state(
        "crtc[45]: crtc-0\n\tactive=1\ncrtc[46]: crtc-1\n\tactive=1\nconnector[50]: Virtual-1\n\tcrtc=crtc-0\nconnector[51]: Virtual-2\n\tcrtc=crtc-1\nconnector[52]: Virtual-3\n\tcrtc=(null)\n",
    );
    let shown = lit(&state).unwrap_or_default();
    assert_eq!(shown, names(&["Virtual-1", "Virtual-2"]));
    assert_eq!(
        verdict(&shown, &names(&["Virtual-2", "Virtual-3"]), 2),
        Err("Virtual-1 is lit but not plugged in".to_string())
    );
    assert_eq!(
        verdict(
            &names(&["Virtual-2"]),
            &names(&["Virtual-2", "Virtual-3"]),
            2
        ),
        Err("only 1 of 2 screens were lit".to_string())
    );
    assert_eq!(
        verdict(
            &names(&["Virtual-2", "Virtual-3"]),
            &names(&["Virtual-2", "Virtual-3"]),
            2
        ),
        Ok(())
    );
    assert_eq!(
        verdict(
            &names(&["Virtual-3"]),
            &names(&["Virtual-2", "Virtual-3"]),
            1
        ),
        Ok(())
    );
}

#[test]
fn a_picture_matches_only_with_the_same_screens_and_no_spare_running_crtc() {
    let both = parse_state(
        "crtc[45]: crtc-0\n\tactive=1\ncrtc[46]: crtc-1\n\tactive=1\nconnector[50]: Virtual-1\n\tcrtc=crtc-0\nconnector[51]: Virtual-2\n\tcrtc=(null)\nconnector[52]: Virtual-3\n\tcrtc=crtc-1\n",
    );
    assert_eq!(shows(&both, &named(&[2, 0])), Ok(()));
    assert!(shows(&both, &named(&[0, 1])).is_err());
    assert!(shows(&both, &named(&[0])).is_err());
    assert!(shows(&both, &named(&[])).is_err());

    let dark = parse_state(
        "crtc[45]: crtc-0\n\tactive=0\ncrtc[46]: crtc-1\n\tactive=0\nconnector[50]: Virtual-1\n\tcrtc=(null)\n",
    );
    assert_eq!(shows(&dark, &named(&[])), Ok(()));
    let left_running = parse_state(
        "crtc[45]: crtc-0\n\tactive=1\ncrtc[46]: crtc-1\n\tactive=0\nconnector[50]: Virtual-1\n\tcrtc=(null)\n",
    );
    assert!(shows(&left_running, &named(&[])).is_err());
}

#[test]
fn screens_are_named_by_their_place_on_the_card_that_is_there_now() {
    let again = parse_state(
        "crtc[45]: crtc-0\n\tactive=1\nconnector[50]: Virtual-4\n\tcrtc=crtc-0\nconnector[51]: Virtual-5\n\tcrtc=(null)\nconnector[52]: Virtual-6\n\tcrtc=(null)\n",
    );
    assert_eq!(
        on_card(&again, &[2, 0]),
        Ok(names(&["Virtual-4", "Virtual-6"]))
    );
    assert!(on_card(&again, &[3]).is_err());
    assert_eq!(shows(&again, &on_card(&again, &[0]).unwrap()), Ok(()));
}

#[test]
fn a_run_is_clean_only_with_the_right_ending_and_no_stalls_or_errors() {
    let good = "bach: stopped cleanly by a stop signal; screens lit since the start: 4; frames per screen now: 90; stalled screens: 0; display errors: 0; places given: 1 1 2";
    assert!(unclean(good, "a stop signal").is_empty());
    assert_eq!(unclean(good, "the time limit").len(), 1);
    assert_eq!(
        unclean(&good.replace("errors: 0", "errors: 2"), "a stop signal").len(),
        1
    );
    assert_eq!(
        unclean(&good.replace("screens: 0", "screens: 1"), "a stop signal").len(),
        1
    );
    assert_eq!(unclean("", "a stop signal").len(), 3);
}

#[test]
fn the_memory_holds_both_screens_only_with_a_set_of_two() {
    assert!(remembers_both(
        b"bach layouts, format 1\nsum 1\nset 1\nx\nset 2\ny\nz\n"
    ));
    assert!(!remembers_both(b""));
    assert!(!remembers_both(
        b"bach layouts, format 1\nsum 1\nset 1\nx\n"
    ));
    assert!(!remembers_both(b"bach layouts, format 1\nsum 1\nset 21\n"));
    assert!(!remembers_both(b"bach layouts, format 1\nsum 1\n set 2\n"));
}

#[test]
fn the_last_line_tells_which_places_sit_where_from_the_left() {
    let line = "bach: stopped cleanly by a stop signal; display errors: 0; desktop: 2 at 0,0 1024x768, 1 at 1024,0 1024x768; places given: 1 2";
    assert_eq!(from_the_left(line), Some(vec![2, 1]));
    assert_eq!(
        from_the_left(&line.replace("2 at 0,0 1024x768, 1 at 1024,0 1024x768", "empty")),
        None
    );
    assert_eq!(from_the_left("bach: places given: 1 2"), None);
    assert_eq!(from_the_left(&line.replace("; places given", "")), None);
    let twice = format!("{}\n{line}", line.replace("2 at 0,0", "7 at 0,0"));
    assert_eq!(from_the_left(&twice), Some(vec![2, 1]));
}

#[test]
fn the_settings_that_shape_two_screens_name_each_by_its_port() {
    assert_eq!(
        shaping("Virtual-2", "Virtual-3"),
        "version 1\n\n// as long as the built-in grace period\ngrace-period-ms 6000\nwindow-manager none\n\nname \"big\" \"port:Virtual-2\"\noutput \"big\" { scale 1.5 }\noutput \"port:Virtual-3\" {\n    turned right\n    flipped yes\n}\n"
    );
}

#[test]
fn two_screens_count_as_shaped_only_with_the_sizes_and_words_the_settings_ask_for() {
    let line = |desktop: &str| {
        format!(
            "bach: place 1 is the monitor \"big\" (\"port:Virtual-2\"): scale 1.5 (from the settings), not turned\nbach: display errors: 0; desktop: {desktop}; places given: 1 2"
        )
    };
    let told = |desktop: &str| unshaped(&line(desktop), "Virtual-2");
    let good = "1 at 0,0 683x512 scale 1.5, 2 at 683,0 768x1024 turned right flipped";
    assert_eq!(told(good), Vec::<String>::new());
    assert_eq!(
        told("2 at 0,0 768x1024 turned right flipped, 1 at 768,0 683x512 scale 1.5"),
        Vec::<String>::new()
    );
    let unshaped_ones = [
        "1 at 0,0 1024x768, 2 at 1024,0 1024x768",
        "1 at 0,0 683x512 scale 1.5, 2 at 683,0 1024x768 turned right flipped",
        "1 at 0,0 683x512 scale 1.5, 2 at 683,0 768x1024 turned right",
        "1 at 0,0 683x512 scale 1.5, 2 at 683,0 768x1024",
        "1 at 0,0 1024x768 scale 1.5, 2 at 1024,0 768x1024 turned right",
        "1 at 0,0 683x512 scale 1.5, 2 at 683,0 512x683 scale 1.5",
        "1 at 0,0 768x1024 turned right, 2 at 768,0 683x512 scale 1.5",
        "1 at 0,0 683x512 scale 1.5, 2 at 700,0 768x1024 turned right",
        "1 at 0,0 683x512 scale 1.5",
        "empty",
    ];
    for desktop in unshaped_ones {
        assert_eq!(
                told(desktop),
                vec![
                    "bach did not give the two screens the scale, the turn and the flip its settings file asks for"
                        .to_string()
                ],
                "{desktop}"
            );
    }
    assert_eq!(
            unshaped(&line(good), "Virtual-1"),
            vec![
                "bach did not say what the monitor it scaled is called, by the name it is given and its own"
                    .to_string()
            ]
        );
    assert_eq!(unshaped("", "Virtual-2").len(), 2);
}

#[test]
fn the_black_box_has_to_tell_each_places_scale_turn_and_flip_and_no_name() {
    let good = "bach-blackbox 1\n1 0 start bach --tty #00000000\n7 40 look place 1 scale_120 180 turn Upright guessed false #00000000\n9 45 look place 2 scale_120 120 turn Right flipped guessed true #00000000\n";
    assert_eq!(misrecorded(good), Vec::<String>::new());
    let untold = "the black box does not say which scale, turn and flip each place got".to_string();
    assert_eq!(
        misrecorded(&good.replace("scale_120 180", "scale_120 120")),
        vec![untold.clone()]
    );
    assert_eq!(
        misrecorded(&good.replace("turn Right", "turn Upright")),
        vec![untold.clone()]
    );
    assert_eq!(
        misrecorded(&good.replace("Right flipped", "Right")),
        vec![untold.clone()]
    );
    assert_eq!(
        misrecorded(&good.replace("guessed false #", "guessed false and more #")),
        vec![untold.clone()]
    );
    assert_eq!(
        misrecorded(&format!(
            "{good}10 46 remark place 1 is the monitor \"port:Virtual-2\" #00000000\n"
        )),
        vec!["the black box holds the name of a monitor".to_string()]
    );
    assert_eq!(
        misrecorded(&format!(
            "{good}10 46 settings Settings {{ names: [\"big\"] }} #00000000\n"
        )),
        vec!["the black box holds the name of a monitor".to_string()]
    );
    assert_eq!(misrecorded(""), vec![untold]);
}

#[test]
fn config_show_counts_only_with_the_source_the_grace_period_and_the_mode_of_place_one() {
    let shown = |place: &str| format!("settings: from the settings file\n{SHOWN_GRACE}\n{place}\n");
    let trial =
        shown("place 1 \"port:Virtual-2\": mode 800x600 (on trial), scale 1 (Bach's guess)");
    assert!(shown_as(&trial, SHOWN_ON_TRIAL));
    assert!(!shown_as(&trial, SHOWN_KEPT));
    let kept = shown("place 1 \"port:Virtual-2\": mode 800x600 (kept with bachctl)");
    assert!(shown_as(&kept, SHOWN_KEPT));
    assert!(!shown_as(
        &shown("place 2 \"port:Virtual-2\": mode 800x600 (on trial)"),
        SHOWN_ON_TRIAL
    ));
    assert!(!shown_as(
        &trial.replace(
            "from the settings file",
            "built-in; there is no settings file"
        ),
        SHOWN_ON_TRIAL
    ));
    assert!(!shown_as(
        &trial.replace("grace-period-ms", "grace"),
        SHOWN_ON_TRIAL
    ));
    assert!(!shown_as(
        &trial.replace("(from the settings)", "(the built-in value)"),
        SHOWN_ON_TRIAL
    ));
    assert!(!shown_as("", SHOWN_ON_TRIAL));
}

#[test]
fn the_black_box_has_to_record_the_commands_with_their_checksums_and_no_name() {
    let good = format!(
        "bach-blackbox 1\n1 0 start bach --tty #00000000\n5 20 command bachctl: place 1 mode 800x600 #1a2b3c4d\n6 15020 command {NOT_KEPT} #00ff00ff\n9 16000 command {COMMAND_KEPT} #deadbeef\n"
    );
    assert_eq!(commands_misrecorded(&good), Vec::<String>::new());
    assert_eq!(
        commands_misrecorded(&good.replace("mode 800x600", "mode 1024x768")),
        vec![
            "the black box does not record the command \"bachctl: place 1 mode 800x600\""
                .to_string()
        ]
    );
    assert_eq!(
        commands_misrecorded(&good.replace("mode 800x600", "mode 800x6000")),
        vec![
            "the black box does not record the command \"bachctl: place 1 mode 800x600\""
                .to_string()
        ]
    );
    assert_eq!(
        commands_misrecorded(&format!(
            "{good}10 16001 remark \"port:Virtual-1\" #00000000\n"
        )),
        vec!["the black box records the name of a monitor".to_string()]
    );
    assert_eq!(
        commands_misrecorded(&good.replace(
            &format!("command {COMMAND_KEPT}"),
            &format!("remark {COMMAND_KEPT}")
        )),
        vec![format!(
            "the black box does not record the command {COMMAND_KEPT:?}"
        )]
    );
    assert_eq!(
        commands_misrecorded(&good.replace(
            "5 20 command bachctl: place 1 mode 800x600 #",
            "5 20 remark saw command bachctl: place 1 mode 800x600 #"
        )),
        vec![
            "the black box does not record the command \"bachctl: place 1 mode 800x600\""
                .to_string()
        ]
    );
    assert_eq!(commands_misrecorded("").len(), 3);
}

#[test]
fn the_sixth_settings_file_makes_the_second_screen_mirror_the_first_on_its_side() {
    assert_eq!(
        mirroring("Virtual-2", "Virtual-3"),
        "version 1\n\n// as long as the built-in grace period\ngrace-period-ms 6000\nwindow-manager none\n\noutput \"port:Virtual-3\" {\n    mirror \"port:Virtual-2\"\n    turned right\n}\n"
    );
}

#[test]
fn a_screen_counts_as_mirroring_only_when_it_left_the_desktop_and_bach_said_so_in_order() {
    let alone =
        "bach: place 1 is the monitor \"port:Virtual-3\": scale 1 (Bach's guess), turned right";
    let other =
        "bach: place 2 is the monitor \"port:Virtual-2\": scale 1 (Bach's guess), not turned";
    let copies = "bach: place 1 is the monitor \"port:Virtual-3\": mirrors place 2, turned right";
    let last =
        |desktop: &str| format!("bach: display errors: 0; desktop: {desktop}; places given: 1 2");
    let good = "2 at 0,0 1024x768, 1 mirrors 2 turned right";
    let printed = |lines: &[&str], desktop: &str| {
        let mut all: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
        all.push(last(desktop));
        all.join("\n")
    };
    let told = |lines: &[&str], desktop: &str| unmirrored(&printed(lines, desktop), "Virtual-3");
    assert_eq!(told(&[alone, other, copies], good), Vec::<String>::new());
    assert_eq!(desktop_told(&last(good)), Some(good));
    assert_eq!(desktop_told("bach: stopped"), None);

    let on_the_desktop =
        "bach did not take the screen that mirrors off the desktop and say whom it mirrors"
            .to_string();
    for desktop in [
        "1 at 0,0 768x1024 turned right, 2 at 768,0 1024x768",
        "1 at 0,0 768x1024 turned right, 2 at 768,0 1024x768, 1 mirrors 2 turned right",
        "2 at 0,0 1024x768",
        "2 at 0,0 1024x768, 1 mirrors 2",
        "2 at 0,0 1024x768, 1 mirrors 1 turned right",
        "1 at 0,0 1024x768, 2 mirrors 1 turned right",
        "empty",
    ] {
        assert_eq!(
            told(&[alone, other, copies], desktop),
            vec![on_the_desktop.clone()],
            "{desktop}"
        );
    }
    let not_alone =
        "bach did not show the screen that is to mirror as an ordinary screen while it was alone"
            .to_string();
    let not_said =
        "bach did not say that the screen mirrors once the other screen was there".to_string();
    assert_eq!(told(&[other, copies], good), vec![not_alone.clone()]);
    assert_eq!(told(&[alone, other], good), vec![not_said.clone()]);
    assert_eq!(told(&[copies, other, alone], good), vec![not_said.clone()]);
    let itself = copies.replace("mirrors place 2", "mirrors place 1");
    assert_eq!(told(&[alone, other, &itself], good), vec![not_said.clone()]);
    assert_eq!(
        unmirrored(&printed(&[alone, other, copies], good), "Virtual-2"),
        vec![not_alone.clone(), not_said.clone()]
    );
    assert_eq!(
        unmirrored("", "Virtual-3"),
        vec![on_the_desktop, not_alone, not_said]
    );
}

#[test]
fn the_file_saved_while_bach_runs_switches_one_screen_off_and_turns_the_other() {
    assert_eq!(
        saved_anew("Virtual-1", "Virtual-2"),
        "version 1\nwindow-manager none\noutput \"port:Virtual-1\" { screen off }\noutput \"port:Virtual-2\" { turned right }\n"
    );
}

#[test]
fn the_file_saved_after_it_asks_another_mode_of_the_screen_that_stays_lit() {
    assert_eq!(
        another_mode("Virtual-1", "Virtual-2"),
        "version 1\nwindow-manager none\noutput \"port:Virtual-1\" { screen off }\noutput \"port:Virtual-2\" {\n    turned right\n    mode \"800x600\"\n}\n"
    );
}

#[test]
fn only_the_modes_of_running_crtcs_are_read_from_the_kernels_state() {
    let state = "plane[31]: plane-0\n\tcrtc=crtc-1\n\tfb=60\n\tactive=1\n\tmode: \"1x1\": 1\ncrtc[45]: crtc-0\n\tenable=0\n\tactive=0\n\tmode: \"\": 0 0 0 0 0 0 0 0 0 0 0x0 0x0\ncrtc[46]: crtc-1\n\tenable=1\n\tactive=1\n\tself_refresh_active=0\n\tmode: \"800x600\": 60 40000 800 840 968 1056 600 601 605 628 0x40 0x5\nconnector[51]: Virtual-2\n\tcrtc=crtc-1\n\tmode: \"2x2\": 2\n";
    assert_eq!(modes_running(state), ["800x600"]);
    assert_eq!(
        modes_running(&state.replace("800x600", "1024x768")),
        ["1024x768"]
    );
    assert_eq!(
        modes_running(&state.replace("enable=0\n\tactive=0", "enable=1\n\tactive=1")),
        ["", "800x600"]
    );
    assert_eq!(
        modes_running(&state.replace("enable=1\n\tactive=1", "enable=1\n\tactive=0")),
        Vec::<String>::new()
    );
    assert_eq!(modes_running(""), Vec::<String>::new());
}

#[test]
fn the_kept_copy_counts_only_when_it_is_the_saved_file() {
    let record = |settings: &str| {
        format!(
            "bach settings that worked, format 2\n{} 1234\n{settings}",
            settings.len()
        )
        .into_bytes()
    };
    assert!(holds(&record("new\n"), b"new\n"));
    for wrong in [
        &record("old\n")[..],
        &record("new\nand more\n"),
        b"new\n",
        b"",
    ] {
        assert!(!holds(wrong, b"new\n"));
    }
    assert!(unkept(&record("new\n"), "new\n", "now").is_empty());
    assert_eq!(
        unkept(&record("old\n"), "new\n", "now"),
        ["bach kept no copy of the settings it read now"]
    );
}

#[test]
fn a_reload_counts_only_with_the_desktop_and_every_line_it_must_say() {
    let again = "bach: settings read again from /run/bach-vm-config/bach/config.kdl";
    let off = "bach: place 1 is the monitor \"port:Virtual-1\": switched off by the settings";
    let mistake = "bach: /run/bach-vm-config/bach/config.kdl:2:17: `grace-period-ms` takes one whole number from 0 to 60000";
    let goes_on = "bach: the settings file was not taken; Bach goes on with the settings it has";
    let ended = |lines: &[&str], lit: u32, desktop: &str| {
        let mut all: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
        all.push(format!(
                "bach: stopped cleanly by a stop signal; screens lit since the start: {lit}; frames per screen now: 90; stalled screens: 0; display errors: 0; desktop: {desktop}; places given: 1 2"
            ));
        not_reread(&all.join("\n"), "Virtual-1")
    };
    let told = |lines: &[&str], desktop: &str| ended(lines, 2, desktop);
    let good = "2 at 0,0 600x800 turned right";
    assert_eq!(
        told(&[again, off, mistake, goes_on], good),
        Vec::<String>::new()
    );
    for lit in [1, 3, 22] {
        assert_eq!(
            ended(&[again, off, mistake, goes_on], lit, good),
            ["bach did not change the mode of the lit screen in place: it lit a screen anew"],
            "{lit}"
        );
    }
    for desktop in [
        "2 at 0,0 768x1024 turned right",
        "2 at 0,0 800x600",
        "1 at 0,0 1024x768, 2 at 1024,0 1024x768",
        "1 at 0,0 1024x768, 2 at 1024,0 768x1024 turned right",
        "2 at 0,0 1024x768",
        "1 at 0,0 1024x768",
        "empty",
    ] {
        assert_eq!(
            told(&[again, off, mistake, goes_on], desktop).len(),
            1,
            "{desktop}"
        );
    }
    assert_eq!(
        told(&[off, mistake, goes_on], good),
        ["bach did not say that it read its settings file again"]
    );
    assert_eq!(
        told(&[again, mistake, goes_on], good),
        ["bach did not say which monitor the settings it read again switch off"]
    );
    let silent = [
        "bach did not say where the mistake in the saved settings file is and that it goes on with the settings it has",
    ];
    assert_eq!(told(&[again, off, goes_on], good), silent);
    assert_eq!(told(&[again, off, mistake], good), silent);
}

#[test]
fn the_black_box_of_a_reload_must_hold_both_readings_and_no_name() {
    let taken = "5 900 settings Settings { grace_period_ms: None, outputs without their names: [{ scale_120: None, turned: None, picture: Own, mode: None, position: None, screen: Some(Off) }] } from File, read again #00000000";
    let left = "9 1900 settings read again and not taken: Mistakes(1); the settings stay as they are #00000000";
    let recording = |lines: &[&str]| format!("bach-blackbox 1\n{}\n", lines.join("\n"));
    assert_eq!(
        rereading_misrecorded(&recording(&[taken, left])),
        Vec::<String>::new()
    );
    assert_eq!(
        rereading_misrecorded(&recording(&[left])),
        ["the black box does not say that the settings were read again"]
    );
    assert_eq!(
        rereading_misrecorded(&recording(&[taken])),
        ["the black box does not say that a broken settings file was left alone"]
    );
    let other =
        "9 1900 settings read again and not taken: Gone; the settings stay as they are #00000000";
    assert_eq!(rereading_misrecorded(&recording(&[taken, other])).len(), 1);
    let named = "3 100 look place 1 is port:Virtual-1 #00000000";
    assert_eq!(
        rereading_misrecorded(&recording(&[taken, left, named])),
        ["the black box holds the name of a monitor"]
    );
}

#[test]
fn a_reload_asked_with_bachctl_must_be_said() {
    let asked =
        "bach: settings read again as bachctl asked, from /run/bach-vm-config/bach/config.kdl";
    let other = "bach: settings read again from /run/bach-vm-config/bach/config.kdl";
    assert_eq!(
        not_reread_as_asked(&[other, asked].join("\n")),
        Vec::<String>::new()
    );
    assert_eq!(
        not_reread_as_asked(other),
        ["bach did not say that it read its settings file again when bachctl asked"]
    );
}

#[test]
fn the_settings_of_the_obeying_run_switch_one_screen_off_and_shape_and_place_two() {
    assert_eq!(
        asking("Virtual-1", "Virtual-2", "Virtual-3"),
        "version 1\n\n// as long as the built-in grace period\ngrace-period-ms 6000\nwindow-manager none\n\noutput \"port:Virtual-1\" { screen off }\noutput \"port:Virtual-2\" {\n    mode \"800x600\"\n    position x=1024 y=0\n}\noutput \"port:Virtual-3\" {\n    mode \"1234x567\"\n    position x=0 y=0\n}\n"
    );
}

#[test]
fn the_settings_count_as_obeyed_only_with_the_desktop_and_the_two_lines_they_ask_for() {
    let off = "bach: place 1 is the monitor \"port:Virtual-1\": switched off by the settings";
    let other = "bach: the monitor \"port:Virtual-3\" (place 3) has no mode of 1234x567; it gets 1024x768 at 60.004 Hz, its own best mode";
    let last =
        |desktop: &str| format!("bach: display errors: 0; desktop: {desktop}; places given: 1 2 3");
    let good = "3 at 0,0 1024x768, 2 at 1024,0 800x600";
    let told = |lines: &[&str], desktop: &str| {
        let mut all: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
        all.push(last(desktop));
        disobeyed(&all.join("\n"), "Virtual-1", "Virtual-3")
    };
    assert_eq!(told(&[off, other], good), Vec::<String>::new());

    let not_obeyed = "bach did not give the screens the mode and the positions its settings file asks for, with the switched-off screen off the desktop".to_string();
    for desktop in [
        "2 at 0,0 800x600, 3 at 800,0 1024x768",
        "3 at 0,0 1024x768, 2 at 1024,0 1024x768",
        "2 at 0,0 1024x768, 3 at 1024,0 1024x768",
        "1 at 0,0 1024x768, 2 at 1024,0 800x600",
        "1 at 0,0 1024x768, 3 at 1024,0 1024x768, 2 at 2048,0 800x600",
        "3 at 0,0 1024x768, 2 at 1024,0 800x600, 1 at 1824,0 1024x768",
        "3 at 0,0 1024x768",
        "empty",
    ] {
        assert_eq!(
            told(&[off, other], desktop),
            vec![not_obeyed.clone()],
            "{desktop}"
        );
    }
    let not_off = "bach did not say which monitor its settings switch off".to_string();
    let not_other =
        "bach did not say that a monitor gets another mode than its settings ask for".to_string();
    assert_eq!(told(&[other], good), vec![not_off.clone()]);
    assert_eq!(told(&[off], good), vec![not_other.clone()]);
    let lit = off.replace(
        "switched off by the settings",
        "scale 1 (Bach's guess), not turned",
    );
    assert_eq!(told(&[&lit, other], good), vec![not_off.clone()]);
    let second = off.replace("place 1", "place 2");
    assert_eq!(told(&[&second, other], good), vec![not_off.clone()]);
    let wrong_size = other.replace("it gets 1024x768", "it gets 800x600");
    assert_eq!(told(&[off, &wrong_size], good), vec![not_other.clone()]);
    let nearest = other.replace("its own best mode", "the nearest rate at that size");
    assert_eq!(told(&[off, &nearest], good), vec![not_other.clone()]);
    assert_eq!(
        disobeyed(
            &format!("{off}\n{other}\n{}", last(good)),
            "Virtual-2",
            "Virtual-1"
        ),
        vec![not_off.clone(), not_other.clone()]
    );
    assert_eq!(
        disobeyed("", "Virtual-1", "Virtual-3"),
        vec![not_obeyed, not_off, not_other]
    );
}

#[test]
fn the_black_box_has_to_tell_the_switched_off_place_and_the_other_mode_and_no_name() {
    let good = "bach-blackbox 1\n1 0 start bach --tty #00000000\n6 38 mode place 3 wanted 1234x567 mhz None gets 1024x768 mhz 60004 OtherSize #00000000\n7 40 look place 1 switched off #00000000\n9 45 look place 2 scale_120 120 turn Upright guessed true #00000000\n";
    assert_eq!(obeying_misrecorded(good), Vec::<String>::new());
    let no_switch = "the black box does not say which place is switched off".to_string();
    let no_mode =
        "the black box does not say that a place got another mode than was wanted".to_string();
    for (was, now, problem) in [
        (
            "look place 1 switched off",
            "look place 2 switched off",
            &no_switch,
        ),
        ("switched off #", "switched off and on #", &no_switch),
        (
            "look place 1 switched off",
            "look place 1 scale_120 120",
            &no_switch,
        ),
        ("mode place 3", "mode place 2", &no_mode),
        ("wanted 1234x567", "wanted 800x600", &no_mode),
        ("gets 1024x768", "gets 800x600", &no_mode),
        ("mhz None gets", "mhz Some(60000) gets", &no_mode),
    ] {
        assert_eq!(
            obeying_misrecorded(&good.replace(was, now)),
            vec![problem.clone()],
            "{was}"
        );
    }
    assert_eq!(
        obeying_misrecorded(&format!(
            "{good}10 46 remark place 1 is the monitor \"port:Virtual-1\" #00000000\n"
        )),
        vec!["the black box holds the name of a monitor".to_string()]
    );
    assert_eq!(obeying_misrecorded(""), vec![no_switch, no_mode]);
}

#[test]
fn the_black_box_has_to_tell_which_place_mirrors_which_and_no_name() {
    let good = "bach-blackbox 1\n1 0 start bach --tty #00000000\n7 40 look place 1 scale_120 120 turn Right guessed true #00000000\n9 45 look place 2 scale_120 120 turn Upright guessed true #00000000\n9 46 look place 1 mirrors 2 turn Right #00000000\n";
    assert_eq!(mirror_misrecorded(good), Vec::<String>::new());
    let untold = "the black box does not say which place mirrors which".to_string();
    for (was, now) in [
        ("mirrors 2 turn Right", "mirrors 1 turn Right"),
        ("mirrors 2 turn Right", "mirrors 2 turn Upright"),
        ("mirrors 2 turn Right #", "mirrors 2 turn Right and more #"),
        ("look place 1 mirrors", "look place 2 mirrors"),
        (
            "place 1 scale_120 120 turn Right",
            "place 1 scale_120 120 turn Upright",
        ),
        ("look place 2 scale_120", "look place 3 scale_120"),
    ] {
        assert_eq!(
            mirror_misrecorded(&good.replace(was, now)),
            vec![untold.clone()],
            "{was}"
        );
    }
    assert_eq!(
        mirror_misrecorded(&format!(
            "{good}10 46 remark place 1 is the monitor \"port:Virtual-2\" #00000000\n"
        )),
        vec!["the black box holds the name of a monitor".to_string()]
    );
    assert_eq!(mirror_misrecorded(""), vec![untold]);
}

#[test]
fn places_count_as_from_the_left_only_when_they_stand_side_by_side() {
    let line =
        |desktop: &str| format!("bach: display errors: 0; desktop: {desktop}; places given: 2 3");
    let told = |desktop: &str| from_the_left(&line(desktop));
    assert_eq!(
        told("2 at 0,0 1024x768, 3 at 1024,0 1280x720"),
        Some(vec![2, 3])
    );
    assert_eq!(told("2 at 0,0 1024x768"), Some(vec![2]));
    assert_eq!(
        told("2 at 0,0 683x512 scale 1.5, 3 at 683,0 768x1024 turned right"),
        Some(vec![2, 3])
    );
    assert_eq!(
        told("2 at 0,0 683x512 scale 1.5 turned left, 3 at 684,0 768x1024"),
        None
    );
    assert_eq!(told("2 at 0,0 1024x768, 3 at 0,0 1024x768"), None);
    assert_eq!(told("2 at 0,0 1024x768, 3 at 1000,0 1024x768"), None);
    assert_eq!(told("2 at 0,0 1024x768, 3 at 1030,0 1024x768"), None);
    assert_eq!(told("2 at 0,0 1024x768, 3 at 1024,10 1024x768"), None);
    assert_eq!(told("2 at 10,0 1024x768"), None);
    assert_eq!(told("2 at 0,0 0x768"), None);
    assert_eq!(told("2 at 0,0 1024x0"), None);
    assert_eq!(told("2 at 0,0 1024"), None);
    assert_eq!(told("2 at 0 1024x768"), None);
    assert_eq!(told("2 at -5,0 1024x768"), None);
    assert_eq!(told("two at 0,0 1024x768"), None);
    assert_eq!(told("2 0,0 1024x768"), None);
}

#[test]
fn a_mistaken_settings_file_has_to_be_named_and_replaced_by_the_kept_copy() {
    let good = format!(
        "bach: {MISTAKE_NAMED}`grace-period-ms` takes one whole number from 0 to 60000\n{FELL_BACK}\n"
    );
    assert!(unrecovered(&good).is_empty());
    assert_eq!(
        unrecovered(&good.replace(FELL_BACK, "bach: using the built-in settings")),
        vec![
            "bach did not go back to the last settings that worked when its settings file had a mistake"
        ]
    );
    assert_eq!(unrecovered(&good.replace(":2:17:", ":1:1:")).len(), 1);
    assert_eq!(unrecovered("").len(), 2);
}

#[test]
fn a_run_starts_only_with_exactly_the_two_screens_it_plans_for() {
    let screens = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    assert_eq!(
        as_planned(screens(&["Virtual-2", "Virtual-3"])),
        Ok(screens(&["Virtual-2", "Virtual-3"]))
    );
    assert_eq!(
        as_planned(screens(&["Virtual-2"])),
        Err(
            "VKMS shows [\"Virtual-2\"] plugged in, not [\"Virtual-2\", \"Virtual-3\"]".to_string()
        )
    );
    assert!(as_planned(screens(&["Virtual-3"])).is_err());
    assert!(as_planned(screens(&[])).is_err());
    assert!(as_planned(screens(&["Virtual-1", "Virtual-2", "Virtual-3"])).is_err());
    assert!(as_planned(screens(&["Virtual-1", "Virtual-2"])).is_err());
}

#[test]
fn a_start_where_no_seat_answers_must_fail_and_say_why() {
    let said = "bach: cannot take over the seat, run it from a text console: no seat\n";
    assert!(refused(Some(1), said).is_empty());
    assert_eq!(
        refused(Some(0), said),
        ["bach claimed success where no seat answers"]
    );
    assert_eq!(
        refused(Some(101), said),
        ["bach ended with 101 where no seat answers, not with 1"]
    );
    assert_eq!(
        refused(None, said),
        ["bach was ended by a signal where no seat answers"]
    );
    assert_eq!(
        refused(Some(1), "thread main panicked\n"),
        ["bach did not say that it cannot take over the seat"]
    );
    assert_eq!(
        refused(Some(1), "a remark about bach: cannot take over the seat\n").len(),
        1
    );
    assert_eq!(refused(Some(0), "").len(), 2);
}

#[test]
fn nothing_of_bach_may_be_left_after_it_ended() {
    let clean = || Left {
        lit: Vec::new(),
        owners: 0,
        console: Some(0),
        files: Vec::new(),
        programs: Vec::new(),
    };
    assert!(leftovers(&clean()).is_empty());
    let lit = Left {
        lit: vec!["Virtual-1".to_string(), "Virtual-2".to_string()],
        ..clean()
    };
    assert_eq!(
        leftovers(&lit),
        ["after bach ended, Virtual-1, Virtual-2 stayed lit"]
    );
    let held = Left {
        owners: 1,
        ..clean()
    };
    assert_eq!(
        leftovers(&held),
        ["after bach ended, 1 programs still held the graphics card"]
    );
    let graphics = Left {
        console: Some(1),
        ..clean()
    };
    assert_eq!(
        leftovers(&graphics),
        ["after bach ended, the console was not back in text mode"]
    );
    for (name, counts) in [
        ("wayland-1", true),
        ("wayland-1.lock", true),
        ("bach-wayland-1.sock", true),
        ("bach-wm-wayland-1.sock", true),
        ("bach-wm-wayland-1.default.7", true),
        ("bach-wm-wayland-1.default", false),
        ("bus", false),
    ] {
        assert_eq!(is_bach_s(name), counts, "{name}");
    }
    let socket = Left {
        files: vec![
            "bach-wayland-1.sock".to_string(),
            "wayland-1".to_string(),
            "wayland-1.lock".to_string(),
        ],
        ..clean()
    };
    assert_eq!(
        leftovers(&socket),
        ["bach left its sockets behind: bach-wayland-1.sock, wayland-1, wayland-1.lock"]
    );
    let part = Left {
        programs: vec!["bach --listener (process 7)".to_string()],
        ..clean()
    };
    assert_eq!(
        leftovers(&part),
        ["after bach ended, parts of it still ran: bach --listener (process 7)"]
    );
    let all = Left {
        lit: vec!["Virtual-1".to_string()],
        owners: 2,
        console: Some(1),
        files: vec!["wayland-1".to_string()],
        ..part
    };
    assert_eq!(leftovers(&all).len(), 5);
    let unread = Left {
        console: None,
        ..clean()
    };
    assert!(leftovers(&unread).is_empty());
    let unread_and_lit = Left {
        lit: vec!["Virtual-1".to_string()],
        owners: 1,
        console: None,
        files: vec!["wayland-1.lock".to_string()],
        ..clean()
    };
    assert_eq!(leftovers(&unread_and_lit).len(), 3);
}

#[test]
fn every_program_that_holds_the_card_is_counted() {
    let header =
        "             command  tgid dev master a   uid      magic                 name   id\n";
    assert_eq!(holders(header), 0);
    assert_eq!(holders(""), 0);
    let one = format!(
        "{header}               seatd   131   0   y    y     0          0              <unset>    1\n"
    );
    assert_eq!(holders(&one), 1);
    let two = format!(
        "{one}           bach   140   0   n    y     0          0              <unset>    2\n\n"
    );
    assert_eq!(holders(&two), 2);
}

#[test]
fn the_places_have_to_be_exactly_the_ones_wanted() {
    let line = "bach: stopped cleanly by a stop signal; display errors: 0; places given: 1 1 2";
    assert!(placed(line, "places given: 1 1 2"));
    assert!(placed(
        &format!("a remark\n{line}\n"),
        "places given: 1 1 2"
    ));
    assert!(!placed(&format!("{line} 3"), "places given: 1 1 2"));
    assert!(!placed(
        &line.replace("1 1 2", "1 2 3"),
        "places given: 1 1 2"
    ));
    assert!(!placed("", "places given: 1 1 2"));
}

#[test]
fn only_the_exact_marker_opens_the_guest() {
    assert!(is_test_guest(
        "console=ttyS0 bach.vm_test=1 virtme_hostname=x"
    ));
    assert!(!is_test_guest("root=/dev/sda1 virtme_initmount0=/home"));
    assert!(!is_test_guest("BOOT_IMAGE=/boot/bach.vm_test=1x quiet"));
    assert!(!is_test_guest("init=/sbin/xbach.vm_test=1"));
    assert!(!is_test_guest(""));
}

#[test]
fn a_connector_on_a_stopped_crtc_is_an_error() {
    let state = parse_state(&STATE.replace("crtc=crtc-0\n", "crtc=crtc-1\n"));
    assert!(lit(&state).is_err());
}

#[test]
fn two_connectors_on_one_crtc_is_an_error() {
    let state = parse_state(&format!("{STATE}connector[52]: Virtual-3\n\tcrtc=crtc-0\n"));
    assert!(lit(&state).is_err());
}
#[test]
fn a_run_told_to_draw_with_the_gpu_must_say_so_and_keep_to_it() {
    let drawing = "bach: drawing with the GPU (llvmpipe (LLVM 20.1.2, 256 bits))\n";
    let takes =
        "bach: apps can hand over pictures that the graphics card drew (9 formats and layouts)\n";
    let said = &format!("{drawing}{takes}");
    let status = "bach status\ngraphics card: /dev/dri/card0\ndrawing: the GPU (llvmpipe)\n";
    assert_eq!(not_by_the_gpu(said, status), Vec::<String>::new());
    assert_eq!(
        not_by_the_gpu(drawing, status),
        vec!["bach did not say that apps can hand over pictures of the graphics card".to_string()]
    );
    let by_the_cpu = "bach: drawing with the CPU; as asked\n";
    assert_eq!(
        not_by_the_gpu(by_the_cpu, "graphics card: x\ndrawing: the CPU; as asked\n"),
        vec![
            "bach did not say that it draws with the GPU".to_string(),
            "bach did not say that apps can hand over pictures of the graphics card".to_string(),
            "bachctl status does not say that bach draws with the GPU".to_string(),
        ]
    );
    let one_screen =
        format!("{said}bach: connector::Handle(41) is drawn by the CPU, not by the GPU: planted\n");
    assert_eq!(
        not_by_the_gpu(&one_screen, status),
        vec!["bach drew a screen with the CPU although the GPU's drawing was there".to_string()]
    );
    let gave_up = format!("{said}bach: drawing with the CPU from now on: it broke\n");
    assert_eq!(
        not_by_the_gpu(&gave_up, status),
        vec!["bach gave up drawing with the GPU".to_string()]
    );
}

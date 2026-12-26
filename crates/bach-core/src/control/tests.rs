use super::*;
use crate::wayland::Runner;
use std::io::Read;

const SAYS: &str = "what Bach says\n";

fn folder(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("bach-control-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn wm_wm_restart_and_wm_take_are_requests_and_other_wm_words_are_unclear() {
    assert_eq!(request(b"wm"), Some(Request::Wm));
    assert_eq!(request(b"wm restart"), Some(Request::WmRestart));
    assert_eq!(request(b"wm take"), Some(Request::WmTake));
    for line in [
        &b"wm now"[..],
        b"wm restart now",
        b"wm take bach-wm",
        b"wm ",
    ] {
        assert_eq!(request(line), Some(Request::Unclear(UNCLEAR_WM)));
    }
}

#[test]
fn lock_and_lock_take_are_requests_and_other_lock_words_are_unclear() {
    assert_eq!(request(b"lock"), Some(Request::Lock));
    assert_eq!(request(b"lock take"), Some(Request::LockTake));
    assert_eq!(request(b"lock check"), Some(Request::LockCheck));
    for line in [
        &b"lock now"[..],
        b"lock take swaylock",
        b"lock check now",
        b"lock ",
    ] {
        assert_eq!(request(line), Some(Request::Unclear(UNCLEAR_LOCK)));
    }
    assert_eq!(request(b"unlock"), None);
    assert_eq!(request(b"locks"), None);
}

#[test]
fn who_takes_the_lock_by_hand_hears_once_whether_it_was_handed_over() {
    assert_eq!(request(b"lock take plain"), Some(Request::LockTakeByHand));
    for line in [&b"lock take swaylock"[..], b"lock take plain swaylock"] {
        assert_eq!(request(line), Some(Request::Unclear(UNCLEAR_LOCK)));
    }
    let folder = folder("lock-taken");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let now = Instant::now();
    let takes = |control: &mut Control| {
        let client = asking(control, "lock take plain\n");
        let served = control.serve(now, |request| {
            assert_eq!(request, Request::LockTakeByHand);
            Said::Taking
        });
        assert_eq!((served.kept, served.answered), (1, 0));
        client
    };
    let first = takes(&mut control);
    let second = takes(&mut control);
    assert_eq!(told(first), format!("failed: {LOCK_TAKEN_AGAIN}\n{DONE}"));
    let session = [("WAYLAND_DISPLAY", "wayland-1".to_string())];
    let process = control.lock_handed(|| lock_taken(&session).into());
    assert_eq!(process.unwrap().process(), std::process::id());
    assert_eq!(
        told(second),
        format!("{LOCK_HANDED}\ntold WAYLAND_DISPLAY=wayland-1\n{DONE}")
    );
    assert!(
        control
            .lock_handed(|| unreachable!("nobody waits for the lock"))
            .is_none()
    );
    drop(takes(&mut control));
    assert!(
        control
            .lock_handed(|| lock_taken(&session).into())
            .is_none()
    );
    let third = takes(&mut control);
    control.lock_not_handed(LOCK_NOT_HANDED);
    assert_eq!(told(third), format!("failed: {LOCK_NOT_HANDED}\n{DONE}"));
}

#[test]
fn who_asks_for_the_lock_hears_it_only_once_every_screen_shows_it() {
    let folder = folder("lock-shown");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let now = Instant::now();
    let locks = |control: &mut Control| {
        let client = asking(control, "lock\n");
        let served = control.serve(now, |request| {
            assert_eq!(request, Request::Lock);
            Said::Locking
        });
        (client, served)
    };
    let (first, served) = locks(&mut control);
    assert_eq!((served.kept, served.answered), (1, 0));
    let (second, _) = locks(&mut control);
    let almost = now + LOCK_SHOWN_WITHIN - Duration::from_millis(1);
    control.lock_seen(LockSeen::NotYet, almost);
    assert!(first.set_nonblocking(true).is_ok());
    let waits = (&first).read(&mut [0; 8]).unwrap_err();
    assert_eq!(waits.kind(), io::ErrorKind::WouldBlock);
    assert!(first.set_nonblocking(false).is_ok());
    control.lock_seen(LockSeen::Shown { since: almost }, almost);
    for client in [first, second] {
        assert_eq!(told(client), format!("{LOCK_SHOWN}\n{DONE}"));
    }
    let (late, _) = locks(&mut control);
    control.lock_seen(LockSeen::NotYet, now + LOCK_SHOWN_WITHIN);
    assert_eq!(told(late), format!("failed: {LOCK_NOT_SHOWN}\n{DONE}"));
    let until = now + LOCK_SHOWN_WITHIN;
    let much_later = until + Duration::from_secs(60);
    let (shown_in_time, _) = locks(&mut control);
    control.lock_seen(LockSeen::Shown { since: almost }, much_later);
    assert_eq!(told(shown_in_time), format!("{LOCK_SHOWN}\n{DONE}"));
    let (shown_late, _) = locks(&mut control);
    control.lock_seen(LockSeen::Shown { since: until }, until);
    let answer = told(shown_late);
    assert_eq!(answer, format!("failed: {LOCK_NOT_SHOWN}\n{DONE}"));
    let (opened, _) = locks(&mut control);
    control.lock_seen(LockSeen::Open, now);
    assert_eq!(told(opened), format!("failed: {LOCK_OPENED}\n{DONE}"));
    let (gone, _) = locks(&mut control);
    drop(gone);
    let mut waiting: Vec<UnixStream> = (1..LOCKING_AT_ONCE)
        .map(|_| locks(&mut control).0)
        .collect();
    let (more, served) = locks(&mut control);
    assert_eq!((served.kept, served.answered), (0, 1));
    assert_eq!(told(more), format!("failed: {LOCK_ASKED_BY_MANY}\n{DONE}"));
    control.lock_seen(LockSeen::Shown { since: now }, now);
    let last = waiting.pop().unwrap();
    assert_eq!(told(last), format!("{LOCK_SHOWN}\n{DONE}"));
    let (again, _) = locks(&mut control);
    control.lock_seen(LockSeen::Shown { since: now }, now);
    assert_eq!(told(again), format!("{LOCK_SHOWN}\n{DONE}"));
}

#[test]
fn who_checks_the_lock_hears_it_only_once_everybody_was_asked() {
    let folder = folder("lock-checked");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let now = Instant::now();
    let checks = |control: &mut Control, now| {
        let client = asking(control, "lock check\n");
        let served = control.serve(now, |request| {
            assert_eq!(request, Request::LockCheck);
            Said::Checking
        });
        (client, served)
    };
    let unasked = || -> String { unreachable!("not everybody was asked") };
    assert_eq!(control.checks_until(), None);
    control.lock_checked(|| unreachable!("nobody waits"), unasked, now);
    let (first, served) = checks(&mut control, now);
    assert_eq!((served.kept, served.answered), (1, 0));
    let until = now + LOCK_CHECKED_WITHIN;
    let almost = until - Duration::from_millis(1);
    let (second, _) = checks(&mut control, almost);
    assert_eq!(control.checks_until(), Some(until));
    control.lock_checked(|| LockChecked::NotYet, unasked, almost);
    assert!(first.set_nonblocking(true).is_ok());
    let waits = (&first).read(&mut [0; 8]).unwrap_err();
    assert_eq!(waits.kind(), io::ErrorKind::WouldBlock);
    assert!(first.set_nonblocking(false).is_ok());
    control.lock_checked(|| LockChecked::NotYet, unasked, until);
    assert_eq!(told(first), format!("failed: {LOCK_CHECKED_LATE}\n{DONE}"));
    assert_eq!(control.checks_until(), Some(almost + LOCK_CHECKED_WITHIN));
    let (third, _) = checks(&mut control, until);
    let everybody = || LockChecked::Asked("Bach asked everybody".to_string());
    let as_it_stands = || format!("lock: open\n{END}");
    let much_later = until + Duration::from_secs(600);
    control.lock_checked(everybody, as_it_stands, much_later);
    for client in [second, third] {
        let whole = format!("Bach asked everybody\nlock: open\n{END}{DONE}");
        assert_eq!(told(client), whole);
    }
    assert_eq!(control.checks_until(), None);
    let (locked, _) = checks(&mut control, now);
    control.lock_checked(
        || LockChecked::Not(LOCK_NOT_CHECKED.to_string()),
        unasked,
        now,
    );
    assert_eq!(told(locked), format!("failed: {LOCK_NOT_CHECKED}\n{DONE}"));
    let waiting: Vec<UnixStream> = (0..CHECKING_AT_ONCE)
        .map(|_| checks(&mut control, now).0)
        .collect();
    let more = asking(&control, "lock check\n");
    let served = control.serve(now, |_| unreachable!("the round of the others goes on"));
    assert_eq!((served.kept, served.answered), (0, 1));
    let many = format!("failed: {LOCK_CHECKED_BY_MANY}\n{DONE}");
    assert_eq!(told(more), many);
    drop(waiting);
    control.lock_checked(everybody, as_it_stands, now);
    assert_eq!(control.checks_until(), None);
}

#[test]
fn a_screenshot_lists_each_screen_with_its_place_and_size() {
    assert_eq!(request(b"screenshot"), Some(Request::Screenshot));
    assert_eq!(request(b"screenshot now"), None);
    let shots = shots_of(&[
        (
            Some(2),
            Latest::Picture {
                width: 3840,
                height: 2160,
            },
        ),
        (
            None,
            Latest::Picture {
                width: 1024,
                height: 768,
            },
        ),
    ])
    .unwrap();
    assert_eq!(
        shots.iter().map(|shot| shot.at).collect::<Vec<_>>(),
        [0, 3840 * 2160 * 4]
    );
    assert_eq!(
        shot(&shots),
        format!(
            "{SHOT_HANDED}\nscreen 1 place 2 3840x2160 rgba\nscreen 2 place - 1024x768 rgba\n{DONE}"
        )
    );
    assert_eq!(
        not_shot(SHOT_LOCKED),
        format!("refused: no screenshot: the session is locked\n{DONE}")
    );
    assert_eq!(
        shot_remark(2),
        "the pictures of 2 screens were copied for a screenshot bachctl asked for",
        "the remark is made before the answer is sent, so it does not say that bachctl got them"
    );
}

#[test]
fn a_screenshot_is_of_every_lit_screen_or_of_none() {
    let fine = Latest::Picture {
        width: 1024,
        height: 768,
    };
    let big = Latest::Picture {
        width: 7680,
        height: 4320,
    };
    assert_eq!(shots_of(&[]), Err(SHOT_NOTHING.to_string()));
    assert_eq!(
        shots_of(&[(Some(1), fine), (Some(2), Latest::Nothing)]),
        Err("screen 2 has drawn no picture yet; ask again in a moment".to_string())
    );
    assert_eq!(
            shots_of(&[
                (Some(1), fine),
                (Some(2), Latest::Withheld),
                (Some(3), fine)
            ]),
            Err("the last picture of screen 2 was drawn while the session was locked or with a window hidden from capture in it; ask again in a moment".to_string())
        );
    assert_eq!(
        shots_of(&[
            (Some(1), fine),
            (
                Some(2),
                Latest::Picture {
                    width: 0,
                    height: 768
                }
            )
        ]),
        Err("the last picture of screen 2 has no size".to_string())
    );
    assert_eq!(shots_of(&[(None, big); 4]).map(|shots| shots.len()), Ok(4));
    assert_eq!(
        shots_of(&[(None, big); 5]),
        Err("the pictures of screens 1 to 5 are bigger than 512 MiB together".to_string())
    );
    assert_eq!(
        shots_of(
            &[(
                None,
                Latest::Picture {
                    width: i32::MAX,
                    height: i32::MAX
                }
            ); 3]
        ),
        Err("the pictures of screens 1 to 1 are bigger than 512 MiB together".to_string())
    );
}

#[test]
fn config_show_and_reload_are_requests_and_other_config_words_are_unclear() {
    assert_eq!(request(b"config show"), Some(Request::ConfigShow));
    assert_eq!(request(b"config reload"), Some(Request::ConfigReload));
    for line in [
        &b"config"[..],
        b"config check",
        b"config show now",
        b"config reload now",
        b"config rollback",
        b"config fmt",
    ] {
        assert_eq!(request(line), Some(Request::Unclear(UNCLEAR_CONFIG)));
    }
}

#[test]
fn the_answer_to_reload_ends_like_every_answer() {
    let answer = reading_again();
    assert!(answer.ends_with(DONE), "{answer}");
    assert_eq!(answer.matches('\n').count(), 2, "{answer}");
}

#[test]
fn a_reload_is_refused_with_the_reason_bach_cannot_read_again() {
    assert_eq!(reload_answer(Some(Ok(true))), reading_again());
    assert_eq!(reload_answer(Some(Ok(false))), unclear(NOT_ASKED));
    assert_eq!(reload_answer(None), unclear(NOTHING_WATCHED));
    let thread = not_watching("Resource temporarily unavailable");
    let answer = reload_answer(Some(Err(&thread)));
    assert!(answer.starts_with("refused: the thread that watches the settings file did not start"));
    assert!(answer.ends_with(DONE));
}

#[test]
fn the_settings_shown_begin_with_where_they_come_from_and_the_grace_period() {
    let used = Standing {
        source: Source::File,
        safe_mode: false,
        trouble: None,
    };
    let places = ["place 1 \"A\": scale 1 (Bach's guess)".to_string()];
    assert_eq!(
        settings_shown(used, Grace::Set(6_000), &places),
        format!(
            "settings: from the settings file\ngrace-period-ms 6000 (from the settings)\nplace 1 \"A\": scale 1 (Bach's guess)\n{DONE}"
        )
    );
    let safe = Standing {
        source: Source::BuiltIn,
        safe_mode: true,
        trouble: None,
    };
    let text = settings_shown(safe, Grace::Usual, &[]);
    assert!(text.starts_with("settings: built-in; degraded: safe mode"));
    assert!(text.ends_with(&format!(
        "grace-period-ms 6000 (the built-in value)\n{DONE}"
    )));
    let short = settings_shown(used, Grace::Set(3_000), &[]);
    assert!(short.contains("\ngrace-period-ms 3000 (from the settings)\n"));
}

#[test]
fn a_change_is_read_with_the_words_of_the_settings_file() {
    let place = |n| Who::Place(n);
    let named = |name: &str| Who::Named(name.to_string());
    let output = |who, setting| Some(Request::Output(who, setting));
    assert_eq!(
        request(b"output 2 mode 1920x1080@59.94"),
        output(
            place(2),
            Setting::Mode(Wanted {
                width: 1920,
                height: 1080,
                refresh_mhz: Some(59_940),
            })
        )
    );
    assert_eq!(
        request(b"output DEL-U2720Q-7XYZ scale 1.25"),
        output(
            named("DEL-U2720Q-7XYZ"),
            Setting::Scale(Scale::new(150).unwrap())
        )
    );
    assert_eq!(
        request(b"output 1 turned upside-down"),
        output(place(1), Setting::Turn(Turn::UpsideDown))
    );
    assert_eq!(
        request(b"output 1 turned upright"),
        output(place(1), Setting::Turn(Turn::Upright))
    );
    assert_eq!(
        request(b"output port:HDMI-A-1 position x=-1920 y=0"),
        output(
            named("port:HDMI-A-1"),
            Setting::Position(Point { x: -1920, y: 0 })
        )
    );
    assert_eq!(
        request(b"output 3 screen off"),
        output(place(3), Setting::Off(true))
    );
    assert_eq!(
        request(b"output 3 screen on"),
        output(place(3), Setting::Off(false))
    );
    assert_eq!(
        request(b"output 3 mirror BOE-0A1B"),
        output(place(3), Setting::Mirror(Some("BOE-0A1B".to_string())))
    );
    assert_eq!(
        request(b"output 3 mirror none"),
        output(place(3), Setting::Mirror(None))
    );
    assert_eq!(
        request(b"output 3 flipped yes"),
        output(place(3), Setting::Flip(true))
    );
    assert_eq!(
        request(b"output 3 flipped no"),
        output(place(3), Setting::Flip(false))
    );
    assert_eq!(request(b"keep"), Some(Request::Keep));
    assert_eq!(request(b"revert"), Some(Request::Revert));
    for (line, why) in [
        ("output 2 mode 1920*1080", UNCLEAR_MODE),
        ("output 2 mode 1920x1080 60", UNCLEAR_MODE),
        ("output 2 scale 1.4", UNCLEAR_SCALE),
        ("output 2 turned around", UNCLEAR_TURN),
        ("output 2 position 0 0", UNCLEAR_POSITION),
        ("output 2 position y=0 x=0", UNCLEAR_POSITION),
        ("output 2 screen dim", UNCLEAR_SCREEN),
        ("output 2 mirror 1", UNCLEAR_MIRROR),
        ("output 2 flipped", UNCLEAR_FLIP),
        ("output 2 flipped true", UNCLEAR_FLIP),
        ("output 2 brightness 50", UNCLEAR_SETTING),
        ("output 0 screen off", UNCLEAR_WHO),
        ("output  screen off", UNCLEAR_WHO),
        ("output", UNCLEAR_WHO),
        ("output 2", UNCLEAR_SETTING),
        ("output DEL-U2720Q-7XYZ", UNCLEAR_SETTING),
        ("output 0", UNCLEAR_WHO),
    ] {
        assert_eq!(
            request(line.as_bytes()),
            Some(Request::Unclear(why)),
            "{line}"
        );
    }
    for unknown in ["keep it", "Keep", "outputs 2", "revert now"] {
        assert_eq!(request(unknown.as_bytes()), None, "{unknown}");
    }
    let long = format!("output {} mirror {}", "a".repeat(128), "b".repeat(128));
    assert!(long.len() <= REQUEST_LONGEST);
    assert!(matches!(
        request(long.as_bytes()),
        Some(Request::Output(..))
    ));
    let too_long = format!("output {} screen off", "a".repeat(129));
    assert_eq!(
        request(too_long.as_bytes()),
        Some(Request::Unclear(UNCLEAR_WHO))
    );
    assert_eq!(
        unclear(UNCLEAR_SCREEN),
        format!("refused: {UNCLEAR_SCREEN}\n{DONE}")
    );
}

#[test]
fn the_screens_are_asked_off_and_on_by_lines_of_their_own_and_the_status_says_when_they_are_off() {
    assert_eq!(request(b"screens off"), Some(Request::ScreensOff));
    assert_eq!(request(b"screens on"), Some(Request::ScreensOn));
    for unknown in [
        "screens",
        "screens off now",
        "screen off",
        "screens  on",
        "Screens off",
    ] {
        assert_eq!(request(unknown.as_bytes()), None, "{unknown}");
    }
    assert_eq!(
        switched(true, true),
        "the screens are asked off; `bachctl screens on` or a key press lights them again\nend of answer\n"
    );
    assert_eq!(
        switched(true, false),
        "the screens were asked off already\nend of answer\n"
    );
    assert_eq!(
        switched(false, true),
        "the screens are asked on again\nend of answer\n"
    );
    assert_eq!(
        switched(false, false),
        "the screens were not asked off\nend of answer\n"
    );
}

#[test]
fn a_remark_says_which_screens_an_app_captures() {
    assert_eq!(
        capture_remark(&[1, 3].into()),
        "an app captures the screens of places 1, 3"
    );
    assert_eq!(
        capture_remark(&[].into()),
        "no app captures a screen any more"
    );
}

#[test]
fn a_remark_says_how_many_windows_are_captured() {
    assert_eq!(window_capture_remark(1), "an app captures a window");
    assert_eq!(window_capture_remark(2), "apps capture 2 windows");
    assert_eq!(
        window_capture_remark(0),
        "no app captures a window any more"
    );
}

#[test]
fn the_answer_to_wm_restart_says_what_was_done() {
    assert_eq!(
        wm_restarted(true, true, None),
        "the running window manager is ended and a new one is started\nend of answer\n"
    );
    assert_eq!(
        wm_restarted(true, false, None),
        "the window manager is started\nend of answer\n"
    );
    assert_eq!(
        wm_restarted(true, false, Some("the starter is not running")),
        "refused: the window manager could not be started: the starter is not running\nend of answer\n"
    );
    assert!(
        wm_restarted(true, true, Some("busy"))
            .starts_with("refused: the running window manager is ended, but")
    );
    assert!(wm_restarted(false, true, None).contains("none is started"));
    assert!(wm_restarted(false, false, None).contains("nothing to start"));
}

fn serve(control: &mut Control, now: Instant) -> Served {
    control.serve(now, |_| SAYS.to_string().into())
}

fn asking(control: &Control, request: &str) -> UnixStream {
    let mut client = UnixStream::connect(control.path()).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    client.write_all(request.as_bytes()).unwrap();
    client
}

fn told(mut client: UnixStream) -> String {
    let mut text = String::new();
    client.read_to_string(&mut text).unwrap();
    text
}

#[test]
fn a_client_of_the_same_user_gets_the_status_and_the_socket_is_its_owner_s() {
    let folder = folder("serve");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let mode = std::fs::metadata(control.path())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let client = asking(&control, "status\n");
    let now = Instant::now();
    let served = serve(&mut control, now);
    assert_eq!(served.answered, 1);
    assert_eq!(told(client), SAYS);
    assert_eq!(serve(&mut control, now), Served::default());
}

#[test]
fn one_turn_takes_a_bounded_number_of_clients() {
    let folder = folder("bounded");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let clients: Vec<UnixStream> = (0..ACCEPT_PER_TURN + 2)
        .map(|_| asking(&control, "status\n"))
        .collect();
    let now = Instant::now();
    assert_eq!(serve(&mut control, now).answered, ACCEPT_PER_TURN);
    assert_eq!(serve(&mut control, now).answered, 2);
    drop(clients);
}

#[test]
fn a_request_is_one_line_and_what_follows_it_is_not_read() {
    let mut line = Vec::new();
    assert_eq!(hear(&mut line, b"sta"), Heard::More);
    assert_eq!(hear(&mut line, b"tus\noutput retry\n"), Heard::Whole);
    assert_eq!(line, b"status");
    assert_eq!(request(&line), Some(Request::Status));
    assert_eq!(request(b"output retry"), Some(Request::OutputRetry));
    assert_eq!(
        request(b"output  retry"),
        Some(Request::Unclear(UNCLEAR_WHO))
    );
    assert_eq!(
        request(b"output retry 1"),
        Some(Request::Unclear(UNCLEAR_SETTING))
    );
    assert_eq!(
        retried(0),
        "no monitor is put aside; there is nothing to try again\nend of answer\n"
    );
    assert_eq!(
        retried(1),
        "1 monitor that was put aside is tried again now\nend of answer\n"
    );
    assert_eq!(
        retried(3),
        "3 monitors that were put aside are tried again now\nend of answer\n"
    );
    assert_eq!(request(b"status "), None);
    assert_eq!(request(b"Status"), None);
    assert_eq!(request(b""), None);
    let mut long = Vec::new();
    assert_eq!(hear(&mut long, &[b'a'; REQUEST_LONGEST]), Heard::More);
    assert_eq!(hear(&mut long, b"\n"), Heard::Whole);
    assert_eq!(hear(&mut long, b"a"), Heard::TooLong);
    let mut longer = Vec::new();
    assert_eq!(
        hear(&mut longer, &[b'a'; REQUEST_LONGEST + 1]),
        Heard::TooLong
    );
}

#[test]
fn a_client_that_has_not_asked_yet_is_answered_once_it_asks() {
    let folder = folder("later");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let mut client = asking(&control, "sta");
    let now = Instant::now();
    let first = serve(&mut control, now);
    assert_eq!((first.answered, first.waiting), (0, 1));
    client.write_all(b"tus\n").unwrap();
    let second = serve(&mut control, now + REQUEST_WITHIN / 2);
    assert_eq!((second.answered, second.waiting), (1, 0));
    assert_eq!(told(client), SAYS);
}

#[test]
fn a_client_that_stays_silent_is_let_go_after_a_second_with_nothing() {
    let folder = folder("silent");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let client = asking(&control, "");
    let now = Instant::now();
    assert_eq!(serve(&mut control, now).waiting, 1);
    let almost = REQUEST_WITHIN - Duration::from_millis(1);
    assert_eq!(serve(&mut control, now + almost).waiting, 1);
    let late = serve(&mut control, now + REQUEST_WITHIN);
    assert_eq!((late.waiting, late.unanswered, late.answered), (0, 1, 0));
    assert_eq!(told(client), "");
}

#[test]
fn an_answer_that_comes_later_keeps_one_client_and_never_for_longer_than_three_seconds() {
    let folder = folder("kept");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let first = asking(&control, "screenshot\n");
    let now = Instant::now();
    let served = control.serve(now, |request| {
        assert_eq!(request, Request::Screenshot);
        Said::Later
    });
    assert_eq!((served.kept, served.answered, served.waiting), (1, 0, 0));
    assert!(control.keeps());
    let other = asking(&control, "status\n");
    assert_eq!(serve(&mut control, now).answered, 1);
    assert_eq!(told(other), SAYS);
    assert!(control.keeps());
    assert!(control.answer_kept(|| not_shot(SHOT_SLOW).into(), || now));
    assert!(!control.keeps());
    assert_eq!(
        told(first),
        format!(
            "refused: no screenshot: the graphics card did not finish copying the pictures in time\n{DONE}"
        )
    );
    assert!(!control.answer_kept(|| not_shot(SHOT_SLOW).into(), || now));

    let second = asking(&control, "screenshot\n");
    assert_eq!(control.serve(now, |_| Said::Later).kept, 1);
    let third = asking(&control, "screenshot\n");
    let served = control.serve(now, |_| Said::Later);
    assert_eq!((served.kept, served.unanswered), (1, 1));
    assert_eq!(told(second), "");
    let almost = KEPT_LONGEST - Duration::from_millis(1);
    assert_eq!(serve(&mut control, now + almost).unanswered, 0);
    assert!(control.keeps());
    assert_eq!(serve(&mut control, now + KEPT_LONGEST).unanswered, 1);
    assert!(!control.keeps());
    assert_eq!(told(third), "");

    let (ours, theirs) = UnixStream::pair().unwrap();
    let fourth = asking(&control, "screenshot\n");
    assert_eq!(control.serve(now, |_| Said::Later).kept, 1);
    let clock = std::cell::Cell::new(now + almost);
    let slow = || {
        clock.set(now + KEPT_LONGEST);
        Answer {
            text: shot(&[]),
            handed: Some(OwnedFd::from(theirs)),
        }
    };
    assert!(
        !control.answer_kept(slow, || clock.get()),
        "the time is read once the answer is made, not before"
    );
    assert!(!control.keeps());
    assert_eq!(
        told(fourth),
        "",
        "an answer that is late hands nothing over"
    );
    drop(ours);
    let fifth = asking(&control, "screenshot\n");
    assert_eq!(control.serve(now, |_| Said::Later).kept, 1);
    assert!(control.answer_kept(|| not_shot(SHOT_SLOW).into(), || now + almost));
    assert!(told(fifth).starts_with("refused: no screenshot"));
}

#[test]
fn wm_take_is_answered_with_the_connection_handed_over_beside_the_text() {
    let folder = folder("handed");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let client = asking(&control, "wm take\n");
    let (ours, theirs) = UnixStream::pair().unwrap();
    let mut asked = Vec::new();
    let told = || {
        [
            ("WAYLAND_DISPLAY", "wayland-1"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ("DISPLAY", ":2"),
        ]
        .map(|(name, value)| (name, value.to_string()))
    };
    let mut theirs = Some(theirs);
    let served = control.serve(Instant::now(), |request| {
        asked.push(request);
        Answer {
            text: wm_taken(&told()),
            handed: theirs.take().map(OwnedFd::from),
        }
        .into()
    });
    assert_eq!(served.answered, 1);
    assert_eq!(asked, [Request::WmTake]);
    let mut first = [0_u8; 4096];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = rustix::net::RecvAncillaryBuffer::new(&mut space);
    let got = rustix::net::recvmsg(
        &client,
        &mut [io::IoSliceMut::new(&mut first)],
        &mut ancillary,
        rustix::net::RecvFlags::CMSG_CLOEXEC,
    )
    .unwrap();
    let mut fds: Vec<OwnedFd> = Vec::new();
    for message in ancillary.drain() {
        if let rustix::net::RecvAncillaryMessage::ScmRights(handed) = message {
            fds.extend(handed);
        }
    }
    assert_eq!(fds.len(), 1);
    let mut text = String::from_utf8(first[..got.bytes].to_vec()).unwrap();
    (&client).read_to_string(&mut text).unwrap();
    assert_eq!(text, wm_taken(&told()));
    assert!(text.contains("\ntold DISPLAY=:2\nend"), "{text}");
    for folder in ["/run\nend of answer", "/run/a\tb"] {
        let mut told = told();
        told[1].1 = folder.to_string();
        assert_eq!(wm_taken(&told), wm_taken(&[]));
    }
    assert!(text.ends_with(DONE));
    let mut handed = UnixStream::from(fds.remove(0));
    handed.write_all(b"hello").unwrap();
    let mut heard = [0_u8; 5];
    (&ours).read_exact(&mut heard).unwrap();
    assert_eq!(&heard, b"hello");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_line_finished_after_its_second_is_not_obeyed() {
    let folder = folder("late");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let mut client = asking(&control, "output ");
    let now = Instant::now();
    assert_eq!(serve(&mut control, now).waiting, 1);
    client.write_all(b"retry\n").unwrap();
    let mut obeyed = 0;
    let late = control.serve(now + REQUEST_WITHIN, |_| {
        obeyed += 1;
        retried(1).into()
    });
    assert_eq!((late.waiting, late.unanswered, late.answered), (0, 1, 0));
    assert_eq!(obeyed, 0);
    let mut text = String::new();
    let _ = client.read_to_string(&mut text);
    assert_eq!(text, "");
}

#[test]
fn one_turn_answers_a_bounded_number_of_clients_that_waited() {
    let folder = folder("answers");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let mut clients: Vec<UnixStream> = (0..ASKING_AT_ONCE)
        .map(|_| asking(&control, "sta"))
        .collect();
    let now = Instant::now();
    assert_eq!(serve(&mut control, now).waiting, ACCEPT_PER_TURN);
    assert_eq!(serve(&mut control, now).waiting, ASKING_AT_ONCE);
    for client in &mut clients {
        client.write_all(b"tus\n").unwrap();
    }
    let first = serve(&mut control, now);
    assert_eq!(
        (first.answered, first.waiting),
        (ANSWER_PER_TURN, ASKING_AT_ONCE - ANSWER_PER_TURN)
    );
    let second = serve(&mut control, now);
    assert_eq!(
        (second.answered, second.waiting),
        (ASKING_AT_ONCE - ANSWER_PER_TURN, 0)
    );
    for client in clients {
        assert_eq!(told(client), SAYS);
    }
}

#[test]
fn clients_that_waited_and_new_ones_share_one_turn_s_answers() {
    let folder = folder("shared");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let mut waited: Vec<UnixStream> = (0..ACCEPT_PER_TURN)
        .map(|_| asking(&control, "sta"))
        .collect();
    let now = Instant::now();
    assert_eq!(serve(&mut control, now).waiting, ACCEPT_PER_TURN);
    for client in &mut waited {
        client.write_all(b"tus\n").unwrap();
    }
    let new: Vec<UnixStream> = (0..ACCEPT_PER_TURN)
        .map(|_| asking(&control, "status\n"))
        .collect();
    let first = serve(&mut control, now);
    assert_eq!(
        (first.answered, first.waiting),
        (ANSWER_PER_TURN, ACCEPT_PER_TURN)
    );
    let second = serve(&mut control, now);
    assert_eq!((second.answered, second.waiting), (ACCEPT_PER_TURN, 0));
    for client in waited.into_iter().chain(new) {
        assert_eq!(told(client), SAYS);
    }
}

#[test]
fn a_client_held_back_past_its_second_gets_nothing() {
    let folder = folder("held");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let clients: Vec<UnixStream> = (0..ANSWER_PER_TURN + 1)
        .map(|_| asking(&control, "sta"))
        .collect();
    let now = Instant::now();
    serve(&mut control, now);
    assert_eq!(serve(&mut control, now).waiting, ANSWER_PER_TURN + 1);
    for mut client in &clients {
        client.write_all(b"tus\n").unwrap();
    }
    let first = serve(&mut control, now);
    assert_eq!((first.answered, first.waiting), (ANSWER_PER_TURN, 1));
    let late = serve(&mut control, now + REQUEST_WITHIN);
    assert_eq!((late.answered, late.unanswered, late.waiting), (0, 1, 0));
    drop(clients);
}

#[test]
fn a_request_bach_does_not_know_is_told_so() {
    let folder = folder("unknown");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let client = asking(&control, "make coffee\n");
    let served = serve(&mut control, Instant::now());
    assert_eq!((served.unknown, served.answered), (1, 0));
    assert_eq!(told(client), format!("{UNKNOWN}{DONE}"));
}

#[test]
fn a_request_that_is_too_long_gets_nothing() {
    let folder = folder("long");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let client = asking(&control, &"a".repeat(REQUEST_LONGEST + 1));
    let served = serve(&mut control, Instant::now());
    assert_eq!((served.unanswered, served.waiting), (1, 0));
    drop(served);
    let mut client = client;
    let _ = client.write_all(b"\n");
    let mut text = String::new();
    let _ = client.read_to_string(&mut text);
    assert_eq!(text, "");
}

#[test]
fn only_a_bounded_number_of_clients_wait_and_the_oldest_gives_way() {
    let folder = folder("crowd");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    let now = Instant::now();
    let mut clients = Vec::new();
    for _ in 0..ASKING_AT_ONCE / ACCEPT_PER_TURN {
        clients.extend((0..ACCEPT_PER_TURN).map(|_| asking(&control, "")));
        serve(&mut control, now);
    }
    assert_eq!(serve(&mut control, now).waiting, ASKING_AT_ONCE);
    let newest = asking(&control, "");
    let served = serve(&mut control, now);
    assert_eq!((served.waiting, served.unanswered), (ASKING_AT_ONCE, 1));
    let mut oldest = clients.remove(0);
    let mut text = String::new();
    oldest.read_to_string(&mut text).unwrap();
    assert_eq!(text, "");
    let mut newest = newest;
    newest.write_all(b"status\n").unwrap();
    assert_eq!(serve(&mut control, now).answered, 1);
    assert_eq!(told(newest), SAYS);
}

#[test]
fn a_socket_another_bach_core_answers_on_is_left_alone() {
    let folder = folder("taken");
    let path = socket_path(&folder, "wayland-1");
    let first = Control::bind(path.clone()).unwrap();
    assert!(Control::bind(path.clone()).is_err());
    drop(first);
    assert!(!path.exists());
    std::os::unix::net::UnixListener::bind(&path)
        .map(drop)
        .unwrap();
    assert!(Control::bind(path).is_ok());
}

#[test]
fn a_client_that_left_costs_nothing() {
    let folder = folder("left");
    let mut control = Control::bind(socket_path(&folder, "wayland-1")).unwrap();
    drop(asking(&control, "status\n"));
    let now = Instant::now();
    let served = serve(&mut control, now);
    assert_eq!(served.answered + served.unanswered, 1);
    drop(UnixStream::connect(control.path()).unwrap());
    assert_eq!(serve(&mut control, now).unanswered, 1);
    assert_eq!(serve(&mut control, now), Served::default());
}

#[test]
fn only_a_dead_socket_is_taken_away_and_nothing_else_at_the_path() {
    let folder = folder("other");
    let path = socket_path(&folder, "wayland-1");
    std::fs::write(&path, b"mine").unwrap();
    assert!(matches!(look(&path), Found::Other(_)));
    assert!(Control::bind(path.clone()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"mine");
    std::fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(folder.join("nowhere"), &path).unwrap();
    assert!(matches!(look(&path), Found::Other(_)));
    assert!(Control::bind(path.clone()).is_err());
    assert!(
        std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    std::fs::remove_file(&path).unwrap();
    let live = socket_path(&folder, "wayland-2");
    let other = Control::bind(live.clone()).unwrap();
    std::os::unix::fs::symlink(&live, &path).unwrap();
    assert!(matches!(look(&path), Found::Other(_)));
    assert!(Control::bind(path.clone()).is_err());
    assert!(
        std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    drop(other);
    assert_eq!(look(&live), Found::Nothing);
}

#[test]
fn a_listener_whose_queue_is_full_counts_as_in_use_without_a_wait() {
    let folder = folder("full");
    let path = socket_path(&folder, "wayland-1");
    let listener = rustix::net::socket(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::STREAM,
        None,
    )
    .unwrap();
    let address = rustix::net::SocketAddrUnix::new(&path).unwrap();
    rustix::net::bind(&listener, &address).unwrap();
    rustix::net::listen(&listener, 0).unwrap();
    let mut queued = Vec::new();
    for _ in 0..4 {
        let client = rustix::net::socket_with(
            rustix::net::AddressFamily::UNIX,
            rustix::net::SocketType::STREAM,
            rustix::net::SocketFlags::NONBLOCK,
            None,
        )
        .unwrap();
        let _ = rustix::net::connect(&client, &address);
        queued.push(client);
    }
    let started = std::time::Instant::now();
    assert_eq!(look(&path), Found::Live);
    assert!(Control::bind(path.clone()).is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    drop(listener);
    assert_eq!(look(&path), Found::Stale);
}

#[test]
fn a_socket_put_in_its_place_is_not_taken_away_when_bach_stops() {
    let folder = folder("replaced");
    let path = socket_path(&folder, "wayland-1");
    let control = Control::bind(path.clone()).unwrap();
    std::fs::remove_file(&path).unwrap();
    let other = std::os::unix::net::UnixListener::bind(&path).unwrap();
    drop(control);
    assert_eq!(look(&path), Found::Live);
    drop(other);
}

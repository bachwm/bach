use std::time::Duration;

use bach_config::MAX_ERRORS;
use serde_json::Value;

use super::lock::NO_LOCK_PROGRAM;
use super::monitors::mode;
use super::*;

fn status() -> Status {
    Status {
        version: "0.1.0, built from commit 0123456789ab".to_string(),
        captured_windows: 0,
        card: Some("/dev/dri/card0".to_string()),
        card_passed_over: None,
        other_cards: Vec::new(),
        drawing: Some(Drawing {
            chosen: Chosen::Gpu("Mesa Intel".to_string()),
            by_the_cpu: 0,
        }),
        left_out: None,
        session: "active".to_string(),
        power: Power::On,
        lid: None,
        settings: Standing {
            source: Source::File,
            safe_mode: false,
            trouble: None,
        },
        monitors: vec![MonitorStatus {
            connector: 77,
            other_card: None,
            showing: Showing::Lit(UHD),
            best: Some(UHD),
            failures: 0,
            why: None,
        }],
        screens: vec![ScreenStatus {
            connector: 77,
            other_card: None,
            crtc: 40,
            width: 1920,
            height: 1080,
            frames: 12,
            place: Some(1),
            pictures: 3,
            locked_frames: 0,
            shows_locked: false,
            bared_frames: 0,
            mark: Mark::None,
            stages: None,
            captured: false,
        }],
        wayland: Some(("wayland-1".to_string(), 2)),
        black_box: Some(("/s/bach".to_string(), 0)),
        display_errors: 0,
        main_loop: Some((0, Duration::ZERO)),
        smoothness: Smoothness {
            screens: vec![(
                Some(1),
                Refreshes {
                    all: 600,
                    missed: 3,
                },
            )],
            ..Smoothness::default()
        },
        started_over: None,
        main: None,
        commanded: Commanded::default(),
        lock_line: None,
        does_not_lock: None,
        lock: None,
        locker: None,
        on_login: None,
        monitors_on_login: None,
        awake: Awake::default(),
        wm: None,
        x11: None,
    }
}

const UHD: ModeSeen = ModeSeen {
    width: 3840,
    height: 2160,
    refresh_mhz: 60_000,
};

#[test]
fn the_status_says_that_the_lid_is_closed_and_what_it_keeps_dark() {
    let told = |lid: Option<Vec<u64>>| {
        let text = Status { lid, ..status() }.text();
        let lines = text.lines().filter(|line| line.starts_with("lid: "));
        lines.map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!(told(None), Vec::<String>::new());
    assert_eq!(
        told(Some(Vec::new())),
        ["lid: closed; it keeps no screen dark"]
    );
    assert_eq!(
        told(Some(vec![1])),
        ["lid: closed; place 1 stays dark until it is opened"]
    );
}

fn stands(state: LockState, program: Option<LockProgram>) -> LockStatus {
    LockStatus {
        state,
        program,
        left: 5,
        ..LockStatus::default()
    }
}

fn named(program: &str) -> Option<LockProgram> {
    Some(LockProgram::Named(program.to_string()))
}

#[test]
fn the_status_says_how_the_lock_program_of_the_settings_stands() {
    let says = |state, process, left, back, next: Option<&str>| {
        Status {
            lock: Some(LockedBy::Bach),
            locker: Some(LockStatus {
                process,
                left,
                key: Some("Ctrl+Alt+Shift+l".to_string()),
                back,
                next: next.and_then(named),
                ..stands(state, named("my-lock --big"))
            }),
            ..status()
        }
        .text()
        .lines()
        .filter(|line| line.starts_with("lock: "))
        .collect::<Vec<_>>()
        .join("|")
    };
    let line = |state, process, left, next| says(state, process, left, WayBack::Take, next);
    let status = |state, key: Option<&str>, no_key: Option<&str>| LockStatus {
        key: key.map(str::to_string),
        no_key: no_key.map(str::to_string),
        ..stands(state, named("my-lock"))
    };
    let at = |state, key: Option<&str>, no_key: Option<&str>| status(state, key, no_key).line();
    let ready = |key| status(LockState::Ready, key, None);
    let open = |key, no_key| at(LockState::Ready, key, no_key);
    for (minutes, key, by) in [
        (
            1,
            Some("Pause"),
            "a minute without use, Pause or `bachctl lock`",
        ),
        (
            5,
            Some("Pause"),
            "5 minutes without use, Pause or `bachctl lock`",
        ),
        (60, None, "60 minutes without use or `bachctl lock`"),
    ] {
        let by_time = LockStatus {
            after: Some(Duration::from_secs(minutes * 60)),
            ..ready(key)
        };
        let line = format!("lock: open; {by} locks it with `my-lock`");
        assert_eq!(by_time.line(), line);
        let strict = LockStatus {
            no_app_holds: true,
            ..by_time
        };
        let sure = format!("{line}\nlock: no app can hold it off");
        assert_eq!(strict.line(), sure);
        let never = LockStatus {
            after: None,
            ..strict.clone()
        };
        let locked = LockStatus {
            state: LockState::Held,
            ..strict
        };
        for quiet in [never, locked] {
            assert!(!quiet.line().contains("hold it off"), "{quiet:?}");
        }
    }
    assert_eq!(
        open(Some("Pause"), Some("no such key")),
        "lock: open; Pause or `bachctl lock` locks it with `my-lock`; no such key"
    );
    for (state, says) in [
        (
            LockState::Held,
            "locked by its lock program `my-lock`, 5 restarts are left",
        ),
        (
            LockState::GaveUp,
            "degraded: locked by Bach; its lock program `my-lock` failed and 5 restarts are left: `bachctl lock take` starts it again, and `bachctl lock take PROGRAM` another one",
        ),
    ] {
        let line = |key: Option<&str>, no_key: Option<&str>| at(state, key, no_key);
        assert_eq!(
            line(Some("Pause"), Some("no such key")),
            format!("lock: {says}; its key is Pause; no such key")
        );
        assert_eq!(line(None, None), format!("lock: {says}"));
    }
    assert_eq!(
        open(None, None),
        "lock: open; `bachctl lock` locks it with `my-lock`"
    );
    assert_eq!(
        says(LockState::Ready, None, 5, WayBack::NoStarter, None),
        "lock: degraded: open; Ctrl+Alt+Shift+l or `bachctl lock` locks it, but Bach can start no program any more, because its starter is gone: then `bachctl lock take PROGRAM` brings one in, for example `bachctl lock take swaylock`"
    );
    assert_eq!(
        says(LockState::Held, Some(7), 2, WayBack::NoStarter, None),
        "lock: degraded: locked by its lock program `my-lock --big`, Bach can start no program any more, because its starter is gone, process 7; its key is Ctrl+Alt+Shift+l"
    );
    assert_eq!(
        says(LockState::GaveUp, None, 2, WayBack::NoStarter, None),
        "lock: degraded: locked by Bach; its lock program `my-lock --big` failed and Bach can start no program any more, because its starter is gone: `bachctl lock take PROGRAM` brings one in, for example `bachctl lock take swaylock`; its key is Ctrl+Alt+Shift+l"
    );
    assert_eq!(
        says(LockState::GaveUp, None, 0, WayBack::Another, None),
        "lock: degraded: locked by Bach; its lock program `my-lock --big` failed and no restart is left: `bachctl lock take PROGRAM` brings one in, for example `bachctl lock take swaylock`; its key is Ctrl+Alt+Shift+l"
    );
    assert_eq!(
        line(LockState::Ready, None, 5, None),
        "lock: open; Ctrl+Alt+Shift+l or `bachctl lock` locks it with `my-lock --big`"
    );
    assert_eq!(
        line(LockState::Starting, Some(41), 5, None),
        "lock: locked by Bach; its lock program `my-lock --big` starts, 5 restarts are left, process 41; its key is Ctrl+Alt+Shift+l"
    );
    assert_eq!(
        line(LockState::Held, Some(41), 1, Some("other-lock")),
        "lock: locked by its lock program `my-lock --big`, 1 restart is left, process 41; the next lock starts `other-lock`; its key is Ctrl+Alt+Shift+l"
    );
    assert_eq!(
        line(LockState::Waiting { in_ms: 1_001 }, None, 3, None),
        "lock: locked by Bach; its lock program `my-lock --big` is started again in 2 s, 3 restarts are left; its key is Ctrl+Alt+Shift+l"
    );
    assert_eq!(
        line(LockState::GaveUp, None, 0, None),
        "lock: degraded: locked by Bach; its lock program `my-lock --big` failed and no restart is left: `bachctl lock take` starts it again, and `bachctl lock take PROGRAM` another one; its key is Ctrl+Alt+Shift+l"
    );
}

#[test]
fn the_status_says_that_a_lock_program_was_run_by_hand_and_what_follows_it() {
    let says = |state, program: Option<&str>, left, back| {
        LockStatus {
            by_hand: true,
            left,
            back,
            ..stands(state, program.and_then(named))
        }
        .line()
    };
    let take = WayBack::Take;
    assert_eq!(
        says(LockState::Starting, Some("my-lock"), 5, take),
        "lock: locked by Bach; the lock program of `bachctl lock take` starts, and `my-lock` follows it, 5 restarts are left"
    );
    let by_hand = "locked by the lock program of `bachctl lock take`";
    let held = format!("lock: {by_hand}");
    assert_eq!(
        says(LockState::Held, Some("my-lock"), 1, take),
        format!("{held}; `my-lock` follows it, 1 restart is left")
    );
    assert_eq!(
        says(LockState::Held, Some("my-lock"), 0, take),
        format!("{held}; none follows it, because no restart is left")
    );
    for program in [Some("my-lock"), None] {
        assert_eq!(
            says(LockState::Held, program, 5, WayBack::NoStarter),
            format!(
                "lock: degraded: {by_hand}; none follows it, because Bach can start no program any more, because its starter is gone"
            )
        );
    }
    assert_eq!(
        says(LockState::Held, None, 0, WayBack::Another),
        format!("{held}; none follows it, because {NO_LOCK_PROGRAM}")
    );
    let ended = LockStatus {
        left: 0,
        back: WayBack::Another,
        ..stands(LockState::GaveUp, None)
    };
    assert_eq!(
        ended.line(),
        "lock: degraded: locked by Bach, and the settings named no lock program: `bachctl lock take PROGRAM` brings one in, for example `bachctl lock take swaylock`"
    );
}

#[test]
fn the_status_says_what_the_lock_program_answered_when_it_was_asked_to_prepare() {
    let says = |state, prepared| {
        LockStatus {
            key: Some("Pause".to_string()),
            prepared,
            ..stands(state, named("my-lock"))
        }
        .line()
    };
    let open = "lock: open; Pause or `bachctl lock` locks it with `my-lock`";
    assert_eq!(
        says(LockState::Ready, Some(Prepared::Fits(Vec::new()))),
        open
    );
    let troubles = ["the picture is missing", "no font"].map(str::to_string);
    let troubled = Some(Prepared::Fits(troubles.to_vec()));
    assert_eq!(
        says(LockState::Ready, troubled.clone()),
        format!(
            "{open}\nlock: `my-lock` says: the picture is missing\nlock: `my-lock` says: no font"
        )
    );
    let misfits = Some(Prepared::Misfits(
        "could not start: no such file".to_string(),
    ));
    assert_eq!(
        says(LockState::Ready, misfits.clone()),
        "lock: degraded: open; Pause or `bachctl lock` locks it, but its lock program `my-lock` would fail, because it could not start: no such file"
    );
    for prepared in [troubled, misfits] {
        assert_eq!(says(LockState::Held, prepared), says(LockState::Held, None));
    }
}

#[test]
fn the_status_says_that_bach_locks_without_a_lock_line_or_why_it_does_not() {
    let unasked = |state| LockStatus {
        unasked: true,
        ..stands(state, Some(LockProgram::Own))
    };
    assert_eq!(
        unasked(LockState::Ready).line(),
        "lock: open; `bachctl lock` locks it with Bach's own lock\nlock: config.kdl has no `lock` line, and Bach locks all the same, because the password of this account could open its lock when Bach last found that out; `lock none` there switches that off"
    );
    assert_eq!(
        unasked(LockState::Held).line(),
        "lock: locked by Bach's own lock, 5 restarts are left"
    );
    let why = "it has no password";
    let said = |lock| {
        let status = Status {
            does_not_lock: Some(NoLock::Because(why.to_string())),
            lock,
            ..status()
        };
        let text = status.text();
        let lines = text.lines().filter(|line| line.starts_with("lock: "));
        lines.map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!(
        said(None),
        ["lock: open; Bach does not lock by itself: it has no password"]
    );
    assert_eq!(
        said(Some(LockedBy::Program)),
        ["lock: locked by its lock program"]
    );
}

#[test]
fn the_status_says_when_bachs_own_lock_is_the_one_of_the_settings() {
    let own = |state| stands(state, Some(LockProgram::Own));
    let last = "`bachctl lock take` starts it again, and `bachctl lock take PROGRAM` another one";
    for (state, says) in [
        (
            LockState::Ready,
            "open; `bachctl lock` locks it with Bach's own lock".to_string(),
        ),
        (
            LockState::Starting,
            "locked by Bach; its own lock starts, 5 restarts are left".to_string(),
        ),
        (
            LockState::Held,
            "locked by Bach's own lock, 5 restarts are left".to_string(),
        ),
        (
            LockState::Waiting { in_ms: 1_999 },
            "locked by Bach; its own lock is started again in 2 s, 5 restarts are left".to_string(),
        ),
        (
            LockState::AfterTheSleep,
            "locked by Bach; its own lock starts when the machine wakes up, 5 restarts are left"
                .to_string(),
        ),
        (
            LockState::GaveUp,
            format!(
                "degraded: locked by Bach; its own lock failed and 5 restarts are left: {last}"
            ),
        ),
    ] {
        assert_eq!(own(state).line(), format!("lock: {says}"));
    }
    let prepared = |found| LockStatus {
        prepared: Some(found),
        ..own(LockState::Ready)
    };
    assert_eq!(
        prepared(Prepared::Misfits("could not start: gone".to_string())).line(),
        "lock: degraded: open; `bachctl lock` locks it, but its own lock would fail, because it could not start: gone"
    );
    assert_eq!(
        prepared(Prepared::Fits(vec!["no wallpaper".to_string()])).line(),
        "lock: open; `bachctl lock` locks it with Bach's own lock\nlock: Bach's own lock says: no wallpaper"
    );
    let by_hand = LockStatus {
        by_hand: true,
        ..own(LockState::Held)
    };
    assert_eq!(
        by_hand.line(),
        "lock: locked by the lock program of `bachctl lock take`; Bach's own lock follows it, 5 restarts are left"
    );
    let taken = LockStatus {
        next: Some(LockProgram::Own),
        ..stands(LockState::Held, named("my-lock"))
    };
    assert_eq!(
        taken.line(),
        "lock: locked by its lock program `my-lock`, 5 restarts are left; the next lock starts Bach's own lock"
    );
    let nobody = LockStatus {
        back: WayBack::Own,
        ..stands(LockState::GaveUp, None)
    };
    assert_eq!(
        nobody.line(),
        "lock: degraded: locked by Bach, and the settings named no lock program: `bachctl lock take` starts Bach's own lock, and `bachctl lock take PROGRAM` another one"
    );
}

#[test]
fn the_status_says_why_the_guard_could_not_start() {
    let why = "could not start: `bach-guard` beside bach could not be used when Bach started: gone";
    let unguarded = |state, left, by_hand| {
        LockStatus {
            left,
            by_hand,
            back: WayBack::Another,
            guard: Some(Prepared::Misfits(why.to_string())),
            ..stands(state, Some(LockProgram::Own))
        }
        .line()
    };
    for (state, by_hand, left, says) in [
        (
            LockState::Waiting { in_ms: 900 },
            false,
            1,
            "locked by Bach; its own lock is started again in 1 s, 1 restart is left",
        ),
        (
            LockState::GaveUp,
            false,
            0,
            "degraded: locked by Bach; its own lock failed and no restart is left: `bachctl lock take PROGRAM` brings one in, for example `bachctl lock take swaylock`",
        ),
        (
            LockState::Held,
            true,
            0,
            "locked by the lock program of `bachctl lock take`; none follows it, because no restart is left",
        ),
    ] {
        assert_eq!(
            unguarded(state, left, by_hand),
            format!("lock: {says}\nlock: degraded: Bach's password guard {why}")
        );
    }
    for state in [
        LockState::Ready,
        LockState::Starting,
        LockState::AfterTheSleep,
        LockState::Waiting { in_ms: 0 },
    ] {
        let text = unguarded(state, 3, false);
        let (_, guard) = text.split_once("\nlock: ").unwrap();
        assert_eq!(guard, format!("degraded: Bach's password guard {why}"));
    }
}

#[test]
fn the_status_says_what_the_guard_answered_when_it_was_asked() {
    let file = "there is no service file 'bach-lock' for PAM";
    let module = "PAM cannot load `pam_own.so`, so the right password may be refused";
    let open = "lock: open; `bachctl lock` locks it with `my-lock`";
    let line = |state, guard, stands_in| {
        LockStatus {
            guard,
            stands_in,
            ..stands(state, named("my-lock"))
        }
        .line()
    };
    let guard = |found| line(LockState::Ready, Some(found), None);
    assert_eq!(guard(Prepared::Fits(Vec::new())), open);
    assert_eq!(
        guard(Prepared::Fits(vec![module.to_string(), "no more".into()])),
        format!(
            "{open}\nlock: degraded: Bach's password guard says: {module}\nlock: degraded: Bach's password guard says: no more"
        )
    );
    let cannot = format!("cannot check a password: {file}");
    assert_eq!(
        guard(Prepared::Misfits(cannot.clone())),
        format!("{open}\nlock: degraded: Bach's password guard {cannot}")
    );
    let held = line(
        LockState::Held,
        Some(Prepared::Misfits(cannot.clone())),
        None,
    );
    assert!(held.starts_with("lock: locked by "), "{held}");
    assert!(held.ends_with(&format!("\nlock: degraded: Bach's password guard {cannot}")));
    let needs = format!("needs Bach's password guard, which {cannot}");
    assert_eq!(
        line(LockState::Ready, None, Some(Prepared::Misfits(needs))),
        format!(
            "{open}\nlock: Bach's own lock could not stand in for `my-lock`, because it needs Bach's password guard, which {cannot}"
        )
    );
}

#[test]
fn who_holds_the_lock_off_and_what_was_used_last_stand_under_the_lock() {
    let chrome = Holder {
        name: Some("google-chrome".to_string()),
        program: None,
        process: Some(4711),
        why: Why::Asks,
    };
    let holding = Holding {
        now: std::collections::BTreeSet::from([chrome]),
        ..Holding::default()
    };
    let text = Status {
        locker: Some(LockStatus {
            after: Some(Duration::from_secs(60)),
            ..stands(LockState::Ready, Some(LockProgram::Own))
        }),
        awake: Awake {
            held: Some((What::Lock, holding.clone())),
            unheard: None,
            overdue: Some((
                Duration::from_secs(150),
                Overdue {
                    what: What::Lock,
                    after: Duration::from_secs(60),
                    by: holding.now,
                },
            )),
            last_use: Some(LastUse {
                ago: Duration::from_secs(75),
                by: Some((Touch::Motion, "MX Master 3".to_string())),
            }),
        },
        ..status()
    }
    .text();
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|line| line.starts_with("lock: "));
    let at = at.unwrap();
    assert_eq!(
        lines[at..at + 4],
        [
            "lock: open; a minute without use or `bachctl lock` locks it with Bach's own lock",
            "lock: held off by `google-chrome` (process 4711), which asks to keep the screens on",
            "lock: 2 minutes ago it was due, after a minute without use, and `google-chrome` (process 4711) held it off",
            "last used: 75 s ago: `MX Master 3` moved the pointer",
        ]
    );
}

#[test]
fn a_locked_session_is_called_degraded_exactly_when_the_status_gives_a_reason() {
    let ours = LockProgram::StandsInFor("my-lock".to_string());
    let programs = [None, Some(LockProgram::Own), named("my-lock"), Some(ours)];
    let states = [
        (LockState::Waiting { in_ms: 900 }, false),
        (LockState::GaveUp, false),
        (LockState::AfterTheSleep, false),
        (LockState::AfterTheSleep, true),
        (LockState::Starting, false),
        (LockState::Starting, true),
        (LockState::Held, false),
        (LockState::Held, true),
    ];
    let backs = [WayBack::Take, WayBack::Another, WayBack::NoStarter];
    let gone = "could not start: gone".to_string();
    let reasons = [
        " stands in for `my-lock`",
        " failed and ",
        "locked by Bach, and the settings named no lock program",
        "Bach can start no program any more",
        " did not fit: it could not start: gone",
        "Bach's password guard could not start: gone",
    ];
    for (state, by_hand) in states {
        for (program, back) in programs
            .iter()
            .flat_map(|one| backs.map(|back| (one, back)))
        {
            for (misfit, no_guard) in [(false, false), (true, false), (false, true)] {
                let misfit = misfit.then(|| (LockProgram::Own, gone.clone()));
                let text = LockStatus {
                    by_hand,
                    back,
                    misfits: misfit.into_iter().collect(),
                    guard: no_guard.then(|| Prepared::Misfits(gone.clone())),
                    ..stands(state, program.clone())
                }
                .line();
                assert_eq!(text.lines().count(), 1 + usize::from(no_guard), "{text}");
                for line in text.lines() {
                    let given = reasons.iter().any(|reason| line.contains(reason));
                    assert_eq!(line.starts_with("lock: degraded: "), given, "{text}");
                }
            }
        }
    }
}

#[test]
fn the_status_says_when_bachs_own_lock_stands_in_for_the_one_of_the_settings() {
    let ours = Some(LockProgram::StandsInFor("my-lock".to_string()));
    let misfit = (
        LockProgram::Named("my-lock".to_string()),
        "could not start: gone".to_string(),
    );
    for (state, says) in [
        (
            LockState::Starting,
            "locked by Bach; its own lock starts and stands in for `my-lock`",
        ),
        (
            LockState::Held,
            "locked by Bach's own lock, which stands in for `my-lock`",
        ),
        (
            LockState::Waiting { in_ms: 500 },
            "locked by Bach; its own lock starts in 1 s and stands in for `my-lock`",
        ),
        (
            LockState::AfterTheSleep,
            "locked by Bach; its own lock starts when the machine wakes up and stands in for `my-lock`",
        ),
    ] {
        let stands = LockStatus {
            misfits: vec![misfit.clone()],
            ..stands(state, ours.clone())
        };
        assert_eq!(
            stands.line(),
            format!(
                "lock: degraded: {says}, 5 restarts are left; `my-lock` did not fit: it could not start: gone"
            )
        );
        let alone = LockStatus {
            misfits: Vec::new(),
            ..stands
        };
        assert_eq!(
            alone.line(),
            format!("lock: degraded: {says}, 5 restarts are left")
        );
    }
    let open = |program: &Option<LockProgram>, prepared, stands_in| {
        LockStatus {
            prepared,
            stands_in,
            ..stands(LockState::Ready, program.clone())
        }
        .line()
    };
    let gone = Some(Prepared::Misfits("could not start: gone".to_string()));
    let says = |what: &str| Some(Prepared::Fits(vec![what.to_string()]));
    let instead = "lock: degraded: open; `bachctl lock` locks it with Bach's own lock";
    assert_eq!(
        open(&ours, gone.clone(), says("no wallpaper")),
        format!(
            "{instead}, because its lock program `my-lock` would fail: it could not start: gone\nlock: Bach's own lock says: no wallpaper"
        )
    );
    assert_eq!(
        open(&ours, says("no font"), None),
        format!("{instead}, which stands in for `my-lock`\nlock: `my-lock` says: no font")
    );
    assert_eq!(
        open(&named("my-lock"), None, gone),
        "lock: open; `bachctl lock` locks it with `my-lock`\nlock: Bach's own lock could not stand in for `my-lock`, because it could not start: gone"
    );
}

#[test]
fn what_bach_knows_of_its_own_lock_is_told_while_locked_too() {
    let gone = "could not start: gone";
    let misfits = Some(Prepared::Misfits(gone.to_string()));
    let could_not =
        |whom| format!("\nlock: Bach's own lock could not stand in for {whom}, because it {gone}");
    let locked = |state, program, by_hand| {
        LockStatus {
            by_hand,
            stands_in: misfits.clone(),
            ..stands(state, program)
        }
        .line()
    };
    assert_eq!(
        locked(LockState::Held, named("my-lock"), false),
        format!(
            "lock: locked by its lock program `my-lock`, 5 restarts are left{}",
            could_not("`my-lock`")
        )
    );
    assert_eq!(
        locked(LockState::Held, None, true),
        format!(
            "lock: locked by the lock program of `bachctl lock take`; none follows it, because the settings named no lock program{}",
            could_not("the one of the settings")
        )
    );
    let own = LockStatus {
        misfits: vec![(LockProgram::Own, gone.to_string())],
        ..stands(LockState::Waiting { in_ms: 4_000 }, Some(LockProgram::Own))
    };
    assert_eq!(
        own.line(),
        format!(
            "lock: degraded: locked by Bach; its own lock is started again in 4 s, 5 restarts are left; Bach's own lock did not fit: it {gone}"
        )
    );
    let ours = LockProgram::StandsInFor("my-lock".to_string());
    let follows = |misfits| {
        LockStatus {
            by_hand: true,
            misfits,
            ..stands(LockState::Held, Some(ours.clone()))
        }
        .line()
    };
    let by_hand = "locked by the lock program of `bachctl lock take`; Bach's own lock follows it, 5 restarts are left";
    assert_eq!(follows(Vec::new()), format!("lock: {by_hand}"));
    let theirs = LockProgram::Named("my-lock".to_string());
    let both = [theirs, ours.clone()].map(|who| (who, gone.to_string()));
    assert_eq!(
        follows(both.to_vec()),
        format!(
            "lock: degraded: {by_hand}; `my-lock` did not fit: it {gone}; Bach's own lock did not fit: it {gone}"
        )
    );
}

fn wm(state: WmState) -> WmStatus {
    WmStatus {
        state,
        program: Some("bach-wm --quick".to_string()),
        next: None,
        process: Some(4242),
        failures: 2,
        starter: true,
    }
}

#[test]
fn the_window_manager_line_says_how_it_stands() {
    for (state, said) in [
        (
            WmState::Unconfigured,
            "window manager: none named in the settings; safe mode",
        ),
        (
            WmState::Waiting { in_ms: 1_200 },
            "window manager: started again in 2 s after 2 failures in a row",
        ),
        (
            WmState::Starting,
            "window manager: starting, not in control yet",
        ),
        (
            WmState::InControl { for_ms: 61_999 },
            "window manager: in control for 61 s",
        ),
        (
            WmState::Stopped,
            "window manager: stopped by itself; safe mode until Ctrl+Alt+Shift+R or `bachctl wm restart`",
        ),
        (
            WmState::GaveUp,
            "window manager: degraded: given up after 2 failures in a row; safe mode until Ctrl+Alt+Shift+R or `bachctl wm restart`",
        ),
        (
            WmState::Dropped,
            "window manager: ended by the emergency key; safe mode until Ctrl+Alt+Shift+R or `bachctl wm restart`",
        ),
        (WmState::Taken, "window manager: taken over by hand"),
        (
            WmState::TakenFailed,
            "window manager: the one taken over by hand ended before it took control or broke a rule; safe mode until Ctrl+Alt+Shift+R or `bachctl wm restart`",
        ),
    ] {
        assert_eq!(wm(state).line().shown(), said);
    }
    let mut alone = wm(WmState::Starting);
    alone.starter = false;
    assert_eq!(
        alone.line().shown(),
        "window manager: starting, not in control yet; degraded: no starter, so none can be started"
    );
    let mut status = status();
    status.wm = Some(wm(WmState::InControl { for_ms: 3_000 }));
    let text = status.text();
    assert!(
        text.contains("\nwindow manager: in control for 3 s\nblack box: "),
        "{text}"
    );
}

#[test]
fn the_status_says_how_x11_apps_stand() {
    let line = |state, failures| {
        let mut status = status();
        status.x11 = Some(X11Status {
            display: ":1".to_string(),
            program: "xwayland-satellite".to_string(),
            state,
            failures,
        });
        let text = status.text();
        let line = text.lines().find(|line| line.starts_with("X11 apps: "));
        line.unwrap().to_string()
    };
    assert_eq!(
        line(X11State::Waiting, 0),
        "X11 apps: on :1; xwayland-satellite starts with the first one"
    );
    assert_eq!(
        line(X11State::Waiting, 1),
        "X11 apps: on :1; xwayland-satellite starts with the first one; it ended too soon once"
    );
    assert_eq!(
        line(X11State::Running { process: Some(42) }, 2),
        "X11 apps: on :1; xwayland-satellite runs as process 42; it ended too soon 2 times in a row"
    );
    assert_eq!(
        line(X11State::Running { process: None }, 0),
        "X11 apps: on :1; xwayland-satellite is starting"
    );
    assert_eq!(
        line(X11State::Running { process: Some(42) }, 0),
        "X11 apps: on :1; xwayland-satellite runs as process 42"
    );
    assert_eq!(
        line(X11State::Resting { in_ms: 1_200 }, 3),
        "X11 apps: on :1; degraded: xwayland-satellite can start again in 2 s; it ended too soon 3 times in a row"
    );
    assert!(!status().text().contains("X11"));
}

#[test]
fn bachctl_wm_shows_the_line_the_program_the_process_and_the_failures() {
    assert_eq!(
        wm(WmState::InControl { for_ms: 5_000 }).shown(),
        "window manager: in control for 5 s\nprogram: bach-wm --quick\nprocess: 4242\nfailures in a row: 2"
    );
    let none = WmStatus {
        state: WmState::Unconfigured,
        program: None,
        next: None,
        process: None,
        failures: 0,
        starter: true,
    };
    assert_eq!(
        none.shown(),
        "window manager: none named in the settings; safe mode\nfailures in a row: 0"
    );
    let renamed = WmStatus {
        next: Some("bach-wm --slow".to_string()),
        ..wm(WmState::InControl { for_ms: 5_000 })
    };
    assert!(
        renamed
            .shown()
            .contains("program: bach-wm --quick\nnext start: bach-wm --slow\n"),
        "{}",
        renamed.shown()
    );
}

#[test]
fn the_status_lists_the_changes_made_with_bachctl_and_the_time_left() {
    let mut shown = status();
    shown.commanded = Commanded {
        settings: vec![
            (Some(2), "DEL-1".to_string(), "mode 1920x1080".to_string()),
            (None, "LG-2".to_string(), "screen off".to_string()),
        ],
        left_ms: Some(11_200),
        stopped: false,
        switches: None,
    };
    let text = shown.text();
    assert!(text.contains("changed with bachctl: 2\n  place 2 (DEL-1): mode 1920x1080\n  LG-2, not here: screen off\n"), "{text}");
    assert!(text.contains("on trial: 12 s left; `bachctl keep` keeps the changes, `bachctl revert` puts them back\n"), "{text}");
    shown.commanded.stopped = true;
    assert!(
        shown
            .text()
            .contains("on trial: 12 s left, standing while the screens cannot be seen;")
    );
    let plain = status().text();
    assert!(
        !plain.contains("bachctl:") && !plain.contains("on trial"),
        "{plain}"
    );
}

#[test]
fn the_status_says_when_the_session_is_locked_and_what_each_screen_drew_locked() {
    let open = status().text().replace("settings for the lock: none\n", "");
    assert!(!open.contains("lock"), "{open}");
    let locked = Status {
        lock: Some(LockedBy::Program),
        screens: vec![ScreenStatus {
            locked_frames: 5,
            shows_locked: true,
            pictures: 1,
            ..status().screens[0].clone()
        }],
        ..status()
    }
    .text();
    assert!(
        locked.contains("session: active\nlock: locked by its lock program\n"),
        "{locked}"
    );
    assert!(
        locked.contains(
            "  connector 77 on CRTC 40: 1920x1080, place 1, 12 frames, 5 of them locked, 1 lock pictures\n"
        ),
        "{locked}"
    );
    let bared = Status {
        lock: Some(LockedBy::Program),
        screens: vec![ScreenStatus {
            locked_frames: 5,
            bared_frames: 2,
            ..status().screens[0].clone()
        }],
        ..status()
    }
    .text();
    assert!(
        bared.contains("12 frames, 5 of them locked, 2 locked with app pictures, 3 app pictures\n"),
        "{bared}"
    );
    let left = Status {
        lock: Some(LockedBy::Left),
        ..status()
    }
    .text();
    assert!(
        left.contains("lock: locked; its lock program went away, the next one takes over\n"),
        "{left}"
    );
    let alone = Status {
        lock: Some(LockedBy::Bach),
        screens: vec![ScreenStatus {
            locked_frames: 5,
            shows_locked: true,
            mark: Mark::Padlock,
            stages: None,
            pictures: 0,
            ..status().screens[0].clone()
        }],
        ..status()
    }
    .text();
    assert!(
        alone.contains("lock: locked by Bach; no lock program has taken it over yet\n"),
        "{alone}"
    );
    assert!(
        alone.contains("12 frames, 5 of them locked, 0 lock pictures, padlock shown\n"),
        "{alone}"
    );
    let helped = Status {
        screens: vec![ScreenStatus {
            mark: Mark::WithHelp,
            stages: None,
            pictures: 0,
            ..status().screens[0].clone()
        }],
        ..status()
    }
    .text();
    assert!(
        helped.contains(" pictures, padlock shown with help\n"),
        "{helped}"
    );
}

#[test]
fn the_status_says_what_is_running_and_what_is_degraded() {
    let text = status().text();
    assert!(text.starts_with("bach status\n"));
    assert!(text.contains("graphics card: /dev/dri/card0\ndrawing: the GPU (Mesa Intel)\n"));
    assert!(text.contains("graphics card: /dev/dri/card0\n"));
    assert!(
        text.contains("  connector 77 on CRTC 40: 1920x1080, place 1, 12 frames, 3 app pictures\n")
    );
    assert!(text.contains("wayland: wayland-1, 2 clients\n"));
    assert!(!text.contains("degraded"));
    let degraded = Status {
        card: None,
        drawing: None,
        screens: Vec::new(),
        wayland: None,
        black_box: Some(("/s/bach".to_string(), 3)),
        ..status()
    }
    .text();
    assert!(degraded.contains("graphics card: none; waiting for one\n"));
    assert!(degraded.contains("screens lit: 0\n"));
    assert!(degraded.contains("black box: /s/bach; degraded: 3 entries dropped\n"));
    assert!(degraded.contains("wayland: no socket"));
    assert!(!degraded.contains("started over"));
    assert!(degraded.contains(
        "main loop: watched\nsmoothness:\n  place 1: 3 of 600 refreshes without a new picture\n  work of 8 ms or longer: none\n  app pictures loaded for drawing: 0, 0 MB\ndisplay errors: 0\n"
    ));
    let stood = Status {
        main_loop: Some((3, Duration::from_millis(12_340))),
        ..status()
    }
    .text();
    assert!(
        stood.contains(
            "main loop: watched; it stood still for more than a second 3 times, 12.3 s at the longest\n"
        ),
        "{stood}"
    );
    assert!(!stood.contains("effects:"));
    for (left_out, says) in [
        (LeftOut::Looks, "blurs, shadows and glows"),
        (
            LeftOut::LooksAndAnimations,
            "animations, blurs, shadows and glows",
        ),
    ] {
        let busy = Status {
            left_out: Some(left_out),
            ..status()
        }
        .text();
        let line = format!(
            "\neffects: degraded: {says} are left out until the graphics card keeps up again\nsession: active\n"
        );
        assert!(busy.contains(&line), "{busy}");
    }
    let unwatched = Status {
        main_loop: None,
        ..status()
    }
    .text();
    assert!(
        unwatched.contains("main loop: degraded: nobody watches whether it still turns\n"),
        "{unwatched}"
    );
    let mended = Status {
        started_over: Some((2, "two outputs hold CrtcId(40)".to_string())),
        ..status()
    }
    .text();
    assert!(mended.ends_with(
        "display errors: 0\nscreens: degraded: started over 2 times after a fault in what Bach keeps of them; last: two outputs hold CrtcId(40)\n"
    ), "{mended}");
}

#[test]
fn the_status_says_which_settings_are_used_and_why() {
    let said = |settings: Standing| {
        Status {
            settings,
            ..status()
        }
        .text()
    };
    let file = said(status().settings);
    assert!(file.contains("settings: from the settings file\n"));
    let none = said(Standing {
        source: Source::BuiltIn,
        safe_mode: false,
        trouble: None,
    });
    assert!(none.contains("settings: built-in; there is no settings file\n"));
    assert!(!none.contains("degraded"));
    let safe = said(Standing {
        source: Source::BuiltIn,
        safe_mode: true,
        trouble: None,
    });
    assert!(safe.contains("settings: built-in; degraded: safe mode"));
    let kept = said(Standing {
        source: Source::Kept,
        safe_mode: false,
        trouble: Some(Trouble::Mistakes(3)),
    });
    assert!(kept.contains(
        "settings: degraded: the settings file has 3 mistakes; using the last settings that worked\n"
    ));
    let many = said(Standing {
        source: Source::BuiltIn,
        safe_mode: false,
        trouble: Some(Trouble::Mistakes(MAX_ERRORS)),
    });
    assert!(many.contains(&format!(
        "has at least {MAX_ERRORS} mistakes; using the built-in settings\n"
    )));
    let unread = said(Standing {
        source: Source::BuiltIn,
        safe_mode: false,
        trouble: Some(Trouble::Unreadable),
    });
    assert!(unread.contains(
        "settings: degraded: the settings file cannot be read; using the built-in settings\n"
    ));
    let late = said(Standing {
        source: Source::BuiltIn,
        safe_mode: false,
        trouble: Some(Trouble::NotRead),
    });
    assert!(late.contains("settings: degraded: the settings were not read in time"));
    let gone = said(Standing {
        source: Source::Kept,
        safe_mode: false,
        trouble: Some(Trouble::Gone),
    });
    assert!(gone.contains(
        "settings: degraded: the settings file is gone; using the last settings that worked\n"
    ));
    let broken_save = said(Standing {
        source: Source::Kept,
        safe_mode: false,
        trouble: Some(Trouble::Mistakes(1)),
    });
    assert!(broken_save.contains(
        "settings: degraded: the settings file has 1 mistakes; using the last settings that worked\n"
    ));
}

#[test]
fn the_status_says_what_the_settings_say_about_the_lock() {
    let says = |lock_line: Option<&str>| {
        let text = Status {
            lock_line: lock_line.map(str::to_string),
            ..status()
        }
        .text();
        let mut lines = text
            .lines()
            .skip_while(|line| !line.starts_with("settings: "));
        let line = lines.nth(1).and_then(|line| line.split_once(": "));
        let (name, says) = line.unwrap();
        assert_eq!(name, "settings for the lock");
        says.to_string()
    };
    assert_eq!(says(None), "none");
    for line in [
        "lock none",
        "lock { }",
        "lock { after-minutes 1; held-off-by nothing }",
    ] {
        assert_eq!(says(Some(line)), line);
    }
}

fn monitor(connector: u32, showing: Showing) -> MonitorStatus {
    MonitorStatus {
        connector,
        other_card: None,
        showing,
        best: Some(UHD),
        failures: 0,
        why: None,
    }
}

#[test]
fn the_status_says_when_no_lit_screen_makes_room_for_a_monitor() {
    let text = Status {
        monitors: vec![MonitorStatus {
            why: Some("it does not fit".to_string()),
            ..monitor(79, Showing::NoRoom)
        }],
        ..status()
    }
    .text();
    assert!(
        text.contains(
            "  connector 79: dark; degraded: the display takes none of its modes, and no lit screen makes room for it by stepping down; last: it does not fit\n"
        ),
        "{text}"
    );
}

#[test]
fn the_status_says_why_a_monitor_is_dark_or_stepped_down() {
    let fhd = ModeSeen {
        width: 1920,
        height: 1080,
        refresh_mhz: 59_940,
    };
    let text = Status {
        monitors: vec![
            monitor(77, Showing::Lit(UHD)),
            MonitorStatus {
                why: Some("it does not fit".to_string()),
                ..monitor(78, Showing::Lit(fhd))
            },
            MonitorStatus {
                failures: 3,
                why: Some("x".repeat(WHY_CAP + 50)),
                ..monitor(79, Showing::Dark)
            },
            monitor(80, Showing::SettingUp),
            MonitorStatus {
                failures: 2,
                why: Some("the link could not be retrained".to_string()),
                ..monitor(81, Showing::Lit(UHD))
            },
            monitor(82, Showing::Away),
            monitor(83, Showing::Unsure),
            MonitorStatus {
                why: Some("its frames keep failing: out of memory".to_string()),
                ..monitor(87, Showing::Unsure)
            },
            monitor(84, Showing::NoPipe),
            MonitorStatus {
                best: None,
                ..monitor(85, Showing::NoModes)
            },
            MonitorStatus {
                failures: 6,
                why: Some("the commit failed".to_string()),
                ..monitor(86, Showing::PutAside)
            },
        ],
        ..status()
    }
    .text();
    assert!(text.contains("monitors: 11\n"));
    assert!(text.contains("  connector 77: lit at 3840x2160 at 60 Hz\n"));
    assert!(text.contains(
        "  connector 78: lit at 1920x1080 at 59.94 Hz; degraded: stepped down from 3840x2160 at 60 Hz; last: it does not fit\n"
    ));
    let dark = format!(
        "  connector 79: dark; degraded: 3 failed tries; last: {} [cut]\n",
        "x".repeat(WHY_CAP)
    );
    assert!(text.contains(&dark));
    assert!(text.contains("  connector 80: being set up\n"));
    assert!(text.contains(
        "  connector 81: lit at 3840x2160 at 60 Hz; degraded: 2 failed tries; last: the link could not be retrained\n"
    ));
    assert!(text.contains("  connector 82: not shown while the session is away\n"));
    assert!(text.contains("  connector 83: being checked: whether it is lit is not known yet\n"));
    assert!(text.contains(
        "  connector 87: being checked: whether it is lit is not known yet; last: its frames keep failing: out of memory\n"
    ));
    assert!(text.contains("  connector 84: dark; degraded: no free display pipe"));
    assert!(text.contains("  connector 85: dark; degraded: it offers no mode\n"));
    assert!(text.contains(
        "  connector 86: dark; degraded: put aside after 6 failed tries, tried again every few seconds; last: the commit failed\n"
    ));
    assert!(!text.contains("connector 82: lit"));
    let crowd = Status {
        monitors: (0..100)
            .map(|connector| monitor(connector, Showing::SettingUp))
            .collect(),
        ..status()
    }
    .text();
    assert!(crowd.contains("monitors: 100\n"));
    assert_eq!(crowd.matches("being set up").count(), MONITORS_TOLD);
}

#[test]
fn refresh_rates_that_round_alike_are_told_apart() {
    let at = |refresh_mhz| {
        mode(ModeSeen {
            width: 1920,
            height: 1080,
            refresh_mhz,
        })
    };
    assert_eq!(at(60_000), "1920x1080 at 60 Hz");
    assert_eq!(at(59_940), "1920x1080 at 59.94 Hz");
    assert_eq!(at(59_999), "1920x1080 at 59.999 Hz");
    assert_eq!(at(60_500), "1920x1080 at 60.5 Hz");
    assert_ne!(at(59_940), at(60_000));
}

#[test]
fn the_status_says_when_the_screens_are_off() {
    assert!(!status().text().contains("screens:"));
    let asked = Status {
        power: Power::AskedOff,
        ..status()
    }
    .text();
    assert!(
        asked.contains(
            "session: active\nscreens: asked off, not switched off yet; `bachctl screens on` or a key press lights them again\n"
        ),
        "{asked}"
    );
    assert!(!asked.contains("switched off on request"), "{asked}");
    let off = Status {
        power: Power::Off,
        screens: Vec::new(),
        monitors: vec![MonitorStatus {
            connector: 77,
            other_card: None,
            showing: Showing::Off,
            best: Some(UHD),
            failures: 0,
            why: None,
        }],
        ..status()
    }
    .text();
    assert!(
        off.contains(
            "session: active\nscreens: switched off on request; `bachctl screens on` or a key press lights them again\n"
        ),
        "{off}"
    );
    assert!(
        off.contains("  connector 77: dark; switched off on request\n"),
        "{off}"
    );
    assert!(!off.contains("degraded"), "{off}");
}

#[test]
fn the_status_says_which_screens_an_app_captures() {
    assert!(!status().text().contains("captures"));
    let on = |place, captured| ScreenStatus {
        place: Some(place),
        captured,
        ..status().screens[0].clone()
    };
    let recorded = Status {
        screens: vec![on(1, true), on(2, false), on(3, true)],
        ..status()
    };
    assert!(
        recorded
            .text()
            .contains("\nscreens an app captures: places 1, 3\n")
    );
}

#[test]
fn the_status_says_how_many_windows_are_captured() {
    let shared = Status {
        captured_windows: 2,
        ..status()
    };
    assert!(shared.text().contains("\nwindows an app captures: 2\n"));
}

#[test]
fn the_status_says_what_was_missed_what_was_slow_and_what_was_loaded() {
    let refreshes = |all, missed| Refreshes { all, missed };
    let slow = |times, ms| Slow {
        times,
        longest: Duration::from_millis(ms),
    };
    let mut all = Smoothness {
        screens: vec![(Some(1), refreshes(600, 0)), (None, refreshes(590, 12))],
        frames: Vec::new(),
        slow: Vec::new(),
        loaded: Loaded::default(),
    };
    assert_eq!(
        all.lines().join("\n"),
        "smoothness:\n  place 1: 0 of 600 refreshes without a new picture\n  a screen with no place: 12 of 590 refreshes without a new picture\n  work of 8 ms or longer: none\n  app pictures loaded for drawing: 0, 0 MB"
    );
    all.frames = vec![(Some(1), Frames::default())];
    assert!(
        all.lines().join("\n").contains(
            "  place 1: 0 frames drawn, as much as 0.00 whole ones, 0 % of the screen in each on average\n  work"
        )
    );
    all.slow = vec![(Doing::Drawing, slow(3, 21)), (Doing::Clients, slow(1, 9))];
    all.loaded.picture(33_177_600);
    all.loaded.picture(400);
    assert!(all.lines().join("\n").ends_with(
        "  work of 8 ms or longer: while showing a frame 3 times, 21 ms at the longest; while serving Wayland clients 1 times, 9 ms at the longest\n  app pictures loaded for drawing: 2, 33 MB"
    ));
}

#[test]
fn the_share_of_the_screen_that_was_drawn_is_told_and_never_as_none_when_there_was_some() {
    let told = |drawn: &[(u64, u64)]| {
        let mut frames = Frames::default();
        for (part, whole) in drawn {
            frames.drew(*part, *whole);
        }
        let told = frames.told();
        let (_, rest) = told.split_once(" as much as ").unwrap();
        let (whole, rest) = rest.split_once(" whole ones, ").unwrap();
        let percent = rest.split_once(" %").unwrap().0;
        (whole.to_string(), percent.to_string())
    };
    let is = |drawn: &[(u64, u64)], whole: &str, percent: &str| {
        assert_eq!(told(drawn), (whole.to_string(), percent.to_string()));
    };
    const WHOLE: u64 = 3840 * 2160;
    is(&[(100, 100)], "1.00", "100");
    is(&[(100, 100), (0, 100)], "1.00", "50");
    is(&[(1, WHOLE)], "0.00", "1");
    is(&[(1, WHOLE), (0, WHOLE), (0, WHOLE)], "0.00", "1");
    is(&[(WHOLE / 8, WHOLE); 3], "0.37", "13");
    is(&[(0, 100)], "0.00", "0");
    is(&[(500, 100), (u64::MAX, 1), (1, 0)], "3.00", "100");
}

fn full() -> Status {
    let holder = |why| Holder {
        name: Some("Zoom".to_string()),
        program: Some("zoom".to_string()),
        process: Some(7),
        why,
    };
    let holding = Holding {
        now: [holder(Why::Asks)].into(),
        out_of_sight: [holder(Why::CapturesAWindow)].into(),
    };
    let text = || "x".to_string();
    let after = Duration::from_millis(300_001);
    Status {
        lid: Some(vec![1]),
        settings: Standing {
            source: Source::Kept,
            safe_mode: false,
            trouble: Some(Trouble::Mistakes(2)),
        },
        monitors: vec![MonitorStatus {
            failures: 1,
            why: Some(text()),
            ..monitor(77, Showing::Lit(UHD))
        }],
        smoothness: Smoothness {
            screens: vec![(Some(1), Refreshes::default())],
            frames: vec![(None, Frames::default())],
            slow: vec![(Doing::Drawing, Slow::default())],
            loaded: Loaded::default(),
        },
        started_over: Some((1, text())),
        main: Some(1),
        commanded: Commanded {
            settings: vec![(Some(1), text(), text())],
            left_ms: Some(9),
            stopped: true,
            switches: Some(text()),
        },
        lock_line: Some(text()),
        does_not_lock: Some(NoLock::Because(text())),
        lock: Some(LockedBy::Bach),
        locker: Some(LockStatus {
            process: Some(5),
            key: Some(text()),
            after: Some(after),
            no_key: Some(text()),
            misfits: vec![(LockProgram::Own, text())],
            guard: Some(Prepared::Fits(vec![text()])),
            next: named("next"),
            prepared: Some(Prepared::Misfits(text())),
            stands_in: Some(Prepared::Misfits(text())),
            elsewhere: vec![Login {
                session: text(),
                console: Some(3),
            }],
            ..stands(LockState::Waiting { in_ms: 5 }, named("my-lock"))
        }),
        on_login: Some(OnLogin::Lacks(text())),
        monitors_on_login: Some(OnLogin::Stays(text())),
        awake: Awake {
            held: Some((What::Lock, holding.clone())),
            unheard: Some(Unheard::Another {
                name: Some(text()),
                process: Some(8),
            }),
            overdue: Some((
                after,
                Overdue {
                    what: What::Screens,
                    after,
                    by: holding.now,
                },
            )),
            last_use: Some(LastUse {
                ago: after,
                by: Some((Touch::Key, text())),
            }),
        },
        wm: Some(WmStatus {
            next: Some(text()),
            ..wm(WmState::InControl { for_ms: 9 })
        }),
        x11: Some(X11Status {
            display: ":2".to_string(),
            program: text(),
            state: X11State::Running { process: Some(4) },
            failures: 1,
        }),
        ..status()
    }
}

fn without_each(told: &Value, less: &mut dyn FnMut(Value)) {
    match told {
        Value::Object(fields) => {
            for (name, inner) in fields {
                let mut fewer = fields.clone();
                fewer.remove(name);
                less(Value::Object(fewer));
                without_each(inner, &mut |inner| {
                    let mut other = fields.clone();
                    other.insert(name.clone(), inner);
                    less(Value::Object(other));
                });
            }
        }
        Value::Array(all) => {
            for (at, inner) in all.iter().enumerate() {
                without_each(inner, &mut |inner| {
                    let mut other = all.clone();
                    other[at] = inner;
                    less(Value::Array(other));
                });
            }
        }
        _ => {}
    }
}

#[test]
fn apps_that_keep_the_screens_on_in_a_crowd_leave_the_status_short_enough_to_be_read() {
    let crowd = |why| {
        let one = |process| Holder {
            name: Some("\u{1}".repeat(480)),
            program: Some("\u{1}".repeat(480)),
            process: Some(process),
            why,
        };
        (0..512).map(one).collect()
    };
    let holding = Holding {
        now: crowd(Why::Asks),
        out_of_sight: crowd(Why::CapturesAWindow),
    };
    let overdue = Overdue {
        what: What::Lock,
        after: Duration::from_secs(300),
        by: crowd(Why::Asks),
    };
    let mut status = full();
    status.awake.held = Some((What::Lock, holding));
    status.awake.overdue = Some((Duration::from_secs(9), overdue));
    let whole = status.text();
    let told = status.told();
    assert!(told.len() < 64 * 1024, "{}", told.len());
    let read = Status::read(told.strip_suffix(END).unwrap()).unwrap();
    assert_eq!(read.text(), whole);
}

#[test]
fn a_status_is_read_as_it_was_told_and_one_that_lacks_a_field_is_not_read_at_all() {
    for status in [status(), full()] {
        let told = status.clone().told();
        let told = told.strip_suffix(END).unwrap();
        assert_eq!(told.lines().count(), 1);
        assert_eq!(Status::read(told), Some(status));
    }
    let told = serde_json::to_value(full()).unwrap();
    let mut tried = 0;
    without_each(&told, &mut |fewer| {
        assert_eq!(Status::read(&fewer.to_string()), None, "{fewer}");
        tried += 1;
    });
    assert!(tried > 150, "{tried}");
    let mut more = told;
    more["new"] = Value::Null;
    assert_eq!(Status::read(&more.to_string()), None);
    assert_eq!(Status::read("bach status\nsession: active\n"), None);
}

#[test]
fn the_status_tells_when_screens_of_a_gpu_card_are_drawn_by_the_cpu() {
    let drawn = |chosen: &Chosen, by_the_cpu, lit| {
        let chosen = chosen.clone();
        let drawing = Drawing { chosen, by_the_cpu };
        drawing.said(lit).line(About::Drawing, "").shown()
    };
    let gpu = Chosen::Gpu("Mesa Intel".to_string());
    assert_eq!(drawn(&gpu, 0, 2), "the GPU (Mesa Intel)");
    for (few, lit) in [(1, 2), (1, 1)] {
        let told = format!(
            "the GPU (Mesa Intel); degraded: {few} of {lit} lit screens are drawn by the CPU"
        );
        assert_eq!(drawn(&gpu, few, lit), told);
    }
    let cpu = Chosen::Cpu("as asked".to_string());
    assert_eq!(drawn(&cpu, 2, 2), cpu.said());
}

#[test]
fn each_graphics_card_that_is_not_used_has_a_line_and_a_dark_monitor_on_it_counts() {
    let mut status = status();
    assert!(!status.text().contains("other graphics card"));
    status.other_cards = vec![
        ("0000:01:00.0".to_string(), OtherCard::StaysDark),
        ("0000:0f:00.0".to_string(), OtherCard::Empty),
        ("0000:10:00.0".to_string(), OtherCard::Shows),
    ];
    assert!(status.text().contains(
        "\nother graphics card: 0000:01:00.0; degraded: not used, so a monitor connected to it stays dark\nother graphics card: 0000:0f:00.0; not used, no monitor detected on it\nother graphics card: 0000:10:00.0; shows on its monitors what the first one draws\ndrawing: "
    ));
    status.monitors[0].other_card = Some("0000:10:00.0".to_string());
    status.screens[0].other_card = Some("0000:10:00.0".to_string());
    assert!(
        status
            .text()
            .contains("\n  connector 77 of 0000:10:00.0: lit at ")
    );
    assert!(
        status
            .text()
            .contains("\n  connector 77 of 0000:10:00.0 on CRTC ")
    );
    status.screens[0].stages = Some(Stages {
        drawn: 4_120,
        read: 950,
        waited: 3_200,
        carried: 11_500,
        heard: 60,
        stretches: 9,
        slow: 2,
        ahead: true,
    });
    assert!(status.text().contains(
        " pictures, a picture takes 4.1 ms to draw and read out, 0.9 ms to take in and 11.5 ms to carry over after a wait of 3.2 ms, Bach hears 0.0 ms late that it is shown, 2 of 9 stretches of 120 pictures were slow, drawn one picture ahead\n"
    ));
    status.card_passed_over = Some("0000:09:00.0".to_string());
    assert!(status.text().contains(
        "\ndrawing-card in the settings: degraded: 0000:09:00.0 does not draw, because Bach had to take another card\nother graphics card: "
    ));
    assert_eq!(
        Status::read(status.clone().told().strip_suffix(END).unwrap()),
        Some(status)
    );
}

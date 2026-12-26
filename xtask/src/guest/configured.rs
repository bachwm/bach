use super::*;

pub(super) const WAITED_RUN: u64 = 20;
pub(super) const PLACES_RUN: u64 = 90;
pub(super) const TRIES: usize = 3;
pub(super) const PLACES: &str = "places given: 1 1 1 2 3";
pub(super) const PLACES_BY_THE_COPY: &str = "places given: 1 2";
pub(super) const BESIDE_FROM_THE_LEFT: [u64; 2] = [2, 3];
pub(super) const SECOND_FIRST: [u64; 2] = [2, 1];
pub(super) const SETTINGS_PLACES: &str =
    "version 1\n\n// longer than the built-in 6000\ngrace-period-ms 9000\nwindow-manager none\n";
pub(super) const SETTINGS: &str = "version 1\n\n// as long as the built-in grace period\ngrace-period-ms 6000\nwindow-manager none\n";
pub(super) const BROKEN_SAVE: &str = "version 1\ngrace-period-ms \"long\"\n";
pub(super) const KEPT: &str = "/run/bach-vm-state/bach/settings-that-worked";
pub(super) const KEPT_LOCK: &str = "/run/bach-vm-state/bach/settings-that-worked.lock";
pub(super) const NOT_KEPT_YET: &str =
    "bach: the copy of the settings that worked is not written after 5 seconds";
pub(super) const KEPT_WITHIN: Duration = Duration::from_secs(3);
pub(super) const BOTH_AT_START: Step = Step {
    what: "bach starts again with both screens plugged in",
    changes: &[],
    moves: &[],
    lit: Some(&[0, 1]),
};
pub(super) const MIRROR_ALONE: Step = Step {
    what: "bach starts with only the screen that is to mirror",
    changes: &[],
    moves: &[],
    lit: Some(&[1]),
};
pub(super) const MIRROR_COPIES: Step = Step {
    what: "the screen it is to mirror is plugged in",
    changes: &[(0, true)],
    moves: &[],
    lit: Some(&[0, 1]),
};
pub(super) const FIRST_OFF: Step = Step {
    what: "bach starts with three screens, the first switched off by its settings",
    changes: &[],
    moves: &[],
    lit: Some(&[1, 2]),
};
pub(super) const ONE_FOR_COMMANDS: Step = Step {
    what: "bach starts with one screen to be changed with bachctl",
    changes: &[],
    moves: &[],
    lit: Some(&[0]),
};
pub(super) const COMMANDED_RUN: u64 = 70;
pub(super) const KEPT_RUN: u64 = 20;
pub(super) const TRIAL: Duration = Duration::from_secs(15);
pub(super) const COMMANDED_MODE: &str = "800x600";
pub(super) const OWN_MODE: &str = "1024x768";
pub(super) const TRIAL_ROOM: (u32, u32) = (800, 600);
pub(super) const BEFORE_THE_SAVE: Step = Step {
    what: "bach starts with two screens and settings that say nothing about them",
    changes: &[],
    moves: &[],
    lit: Some(&[0, 1]),
};
pub(super) const AFTER_THE_BROKEN_SAVE: Step = Step {
    what: "the settings file is saved with a mistake",
    changes: &[],
    moves: &[],
    lit: Some(&[1]),
};
pub(super) fn kept_and_placed(bach: &Path, first_problem: bool) -> Result<Vec<String>, String> {
    let stop = |problems: &[String]| enough(first_problem, problems);
    let mut problems = kept_at_the_start(bach)?;
    stop(&problems)?;
    plug(&DOCK_GONE)?;
    plug(SECOND_START.changes)?;
    write_settings(SETTINGS_MISTAKEN)?;
    let mut tries = 0;
    loop {
        tries += 1;
        let before = problems.len();
        let mut quick = false;
        let second = session(bach, SHORT_RUN, Ending::Signal("TERM"), NO_BUS, |child| {
            quick = replug_past_the_kept_grace(child)?;
            Ok(())
        });
        if let Ok(run) = &second {
            problems.extend(unrecovered(&run.printed));
            if quick && run.problem.is_none() && !placed(&run.printed, PLACES_BY_THE_COPY) {
                problems.push(format!(
                    "bach did not report {PLACES_BY_THE_COPY}, so it did not use the settings it kept: they give a place up after half a second"
                ));
            }
        }
        problems.extend(ended(second, "a stop signal"));
        if quick || problems.len() > before {
            break;
        }
        if tries == TRIES {
            problems.push(format!(
                "the VM was too slow {TRIES} times to tell whether the settings Bach kept are used"
            ));
            break;
        }
    }
    stop(&problems)?;
    write_settings(SETTINGS_PLACES)?;
    let held = match hold(Path::new(KEPT_LOCK)) {
        Ok(held) => held,
        Err(problem) => {
            problems.push(problem);
            return Err(problems.join("; "));
        }
    };
    let kept_before = kept_copy();
    let mut tries = 0;
    let mut arranged = false;
    loop {
        tries += 1;
        let before = problems.len();
        let mut quick = false;
        forget_layouts()?;
        let third = session(bach, PLACES_RUN, Ending::Signal("HUP"), NO_BUS, |child| {
            quick = replug(child)?;
            Ok(())
        });
        let unplaced = quick
            && third
                .as_ref()
                .is_ok_and(|run| run.problem.is_none() && !placed(&run.printed, PLACES));
        let unarranged = quick
            && third.as_ref().is_ok_and(|run| {
                run.problem.is_none()
                    && from_the_left(&run.printed) != Some(BESIDE_FROM_THE_LEFT.to_vec())
            });
        let unread = third
            .as_ref()
            .is_ok_and(|run| !run.printed.contains(SETTINGS_READ));
        let unreported = quick
            && third
                .as_ref()
                .is_ok_and(|run| run.problem.is_none() && !run.printed.contains(NOT_KEPT_YET));
        problems.extend(ended(third, "a stop signal"));
        if unread {
            problems.push("bach did not say that it read its settings file".to_string());
        }
        if unplaced {
            problems.push(format!(
                "bach did not report {PLACES}, so it did not keep a place for the 9 seconds its settings file asks for"
            ));
        }
        if unarranged {
            problems.push(
                "bach did not put the screen that was plugged in later to the right of the one that stood"
                    .to_string(),
            );
        }
        if unreported {
            problems.push(
                "bach did not say that the copy of its settings is not written, while another program held the lock on it"
                    .to_string(),
            );
        }
        if quick || problems.len() > before {
            arranged = quick;
            break;
        }
        if tries == TRIES {
            problems.push(format!(
                "the VM was too slow {TRIES} times to tell whether a monitor keeps its place"
            ));
            break;
        }
    }
    if kept_copy() != kept_before {
        problems.push(
            "bach changed the copy of its settings while another program held the lock on it"
                .to_string(),
        );
    }
    drop(held);
    stop(&problems)?;
    let start = if arranged {
        &BOTH_AT_START
    } else {
        plug(&[(0, false)])?;
        &SECOND_START
    };
    let fourth = session(bach, WAITED_RUN, Ending::Signal("INT"), NO_BUS, |child| {
        reach(start, child)?;
        let started = Instant::now();
        while !unkept(&kept_copy(), SETTINGS_PLACES, "").is_empty()
            && started.elapsed() < KEPT_WITHIN
        {
            sleep(POLL);
        }
        Ok(())
    });
    let forgotten = arranged
        && fourth.as_ref().is_ok_and(|run| {
            run.problem.is_none() && from_the_left(&run.printed) != Some(SECOND_FIRST.to_vec())
        });
    problems.extend(ended(fourth, "a stop signal"));
    problems.extend(unkept(&kept_copy(), SETTINGS_PLACES, "at its fourth start"));
    if forgotten {
        problems.push(
            "bach did not put the two screens where they sat before it was started again"
                .to_string(),
        );
    }
    Ok(problems)
}

pub(super) fn kept_at_the_start(bach: &Path) -> Result<Vec<String>, String> {
    write_settings(SETTINGS_FIRST)?;
    let plugged = as_planned(connected()?)?;
    let first = session(bach, WAITED_RUN, Ending::Signal("TERM"), NO_BUS, |child| {
        first_lit(child, &plugged)?;
        let started = Instant::now();
        while !unkept(&kept_copy(), SETTINGS_FIRST, "").is_empty()
            && started.elapsed() < KEPT_WITHIN
        {
            sleep(POLL);
        }
        Ok(())
    });
    let mut problems = ended(first, "a stop signal");
    problems.extend(unkept(&kept_copy(), SETTINGS_FIRST, "at its first start"));
    Ok(problems)
}

pub(super) fn set_up_by_the_file(bach: &Path, first_problem: bool) -> Result<Vec<String>, String> {
    let stop = |problems: &[String]| enough(first_problem, problems);
    let mut problems = Vec::new();
    plug(&DOCK_GONE)?;
    match shaped(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    stop(&problems)?;
    match mirrored(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    stop(&problems)?;
    match obeying(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    stop(&problems)?;
    match called_off(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    stop(&problems)?;
    match rereading(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    stop(&problems)?;
    match profiles::docked(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    stop(&problems)?;
    match drawn_by_the_gpu(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    stop(&problems)?;
    write_settings(SETTINGS)?;
    plug(SECOND_START.changes)?;
    Ok(problems)
}

pub(super) fn asked_with_bachctl(bach: &Path, first_problem: bool) -> Result<Vec<String>, String> {
    let stop = |problems: &[String]| enough(first_problem, problems);
    let mut problems = Vec::new();
    plug(&DOCK_GONE)?;
    match commanded(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    stop(&problems)?;
    match kept_across_a_restart(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    stop(&problems)?;
    forget(KEPT_CHANGES)?;
    match settings_window::settings_window(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    stop(&problems)?;
    forget(KEPT_CHANGES)?;
    match screenshots::screenshots(bach) {
        Ok(found) => problems.extend(found),
        Err(problem) => problems.push(problem),
    }
    forget(KEPT_CHANGES)?;
    Ok(problems)
}

pub(super) fn shaped(bach: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    plug(&[(0, true), (1, true)])?;
    forget_layouts()?;
    let sockets = parse_state(&read_state()?);
    let socket = |index: usize| {
        sockets
            .connectors
            .get(index)
            .map(|(name, _)| name.clone())
            .ok_or_else(|| format!("the card has no connector {index}"))
    };
    let (first, second) = (socket(0)?, socket(1)?);
    write_settings(&shaping(&first, &second))?;
    let fifth = session(bach, WAITED_RUN, Ending::Signal("INT"), NO_BUS, |child| {
        reach(&BOTH_AT_START, child)?;
        let started = Instant::now();
        while fs::read_to_string(BLACK_BOX)
            .map_or(true, |recording| !misrecorded(&recording).is_empty())
            && started.elapsed() < KEPT_WITHIN
        {
            sleep(POLL);
        }
        Ok(())
    });
    if let Ok(run) = &fifth
        && run.problem.is_none()
    {
        problems.extend(unshaped(&run.printed, &first));
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => problems.extend(misrecorded(&recording)),
            Err(error) => {
                problems.push(format!("cannot read the black box {BLACK_BOX}: {error}"));
            }
        }
    }
    problems.extend(ended(fifth, "a stop signal"));
    Ok(problems)
}

pub(super) fn mirrored(bach: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    plug(&[(0, false), (1, true)])?;
    forget_layouts()?;
    let sockets = parse_state(&read_state()?);
    let socket = |index: usize| {
        sockets
            .connectors
            .get(index)
            .map(|(name, _)| name.clone())
            .ok_or_else(|| format!("the card has no connector {index}"))
    };
    let (first, second) = (socket(0)?, socket(1)?);
    write_settings(&mirroring(&first, &second))?;
    let sixth = session(bach, WAITED_RUN, Ending::Signal("INT"), NO_BUS, |child| {
        reach(&MIRROR_ALONE, child)?;
        plug(MIRROR_COPIES.changes)?;
        reach(&MIRROR_COPIES, child)?;
        let mut app = App::start(child)?;
        app.window_answered()?;
        window_drawn_on_both(bach)?;
        app.outputs_told(&format!("{first} {SCREEN_MODE}"))?;
        app.stop()?;
        let started = Instant::now();
        while fs::read_to_string(BLACK_BOX)
            .map_or(true, |recording| !mirror_misrecorded(&recording).is_empty())
            && started.elapsed() < KEPT_WITHIN
        {
            sleep(POLL);
        }
        Ok(())
    });
    if let Ok(run) = &sixth
        && run.problem.is_none()
    {
        problems.extend(unmirrored(&run.printed, &second));
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => problems.extend(mirror_misrecorded(&recording)),
            Err(error) => {
                problems.push(format!("cannot read the black box {BLACK_BOX}: {error}"));
            }
        }
    }
    problems.extend(ended(sixth, "a stop signal"));
    Ok(problems)
}

pub(super) fn obeying(bach: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    plug(&[(0, true), (1, true), (2, true)])?;
    forget_layouts()?;
    let sockets = parse_state(&read_state()?);
    let socket = |index: usize| {
        sockets
            .connectors
            .get(index)
            .map(|(name, _)| name.clone())
            .ok_or_else(|| format!("the card has no connector {index}"))
    };
    let (first, second, third) = (socket(0)?, socket(1)?, socket(2)?);
    write_settings(&asking(&first, &second, &third))?;
    let seventh = session(bach, WAITED_RUN, Ending::Signal("INT"), NO_BUS, |child| {
        reach(&FIRST_OFF, child)?;
        let started = Instant::now();
        while fs::read_to_string(BLACK_BOX).map_or(true, |recording| {
            !obeying_misrecorded(&recording).is_empty()
        }) && started.elapsed() < KEPT_WITHIN
        {
            sleep(POLL);
        }
        Ok(())
    });
    if let Ok(run) = &seventh
        && run.problem.is_none()
    {
        problems.extend(disobeyed(&run.printed, &first, &third));
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => problems.extend(obeying_misrecorded(&recording)),
            Err(error) => {
                problems.push(format!("cannot read the black box {BLACK_BOX}: {error}"));
            }
        }
    }
    problems.extend(ended(seventh, "a stop signal"));
    plug(&[(2, false)])?;
    Ok(problems)
}

pub(super) fn rereading(bach: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    plug(&[(0, true), (1, true)])?;
    forget_layouts()?;
    let sockets = parse_state(&read_state()?);
    let socket = |index: usize| {
        sockets
            .connectors
            .get(index)
            .map(|(name, _)| name.clone())
            .ok_or_else(|| format!("the card has no connector {index}"))
    };
    let (first, second) = (socket(0)?, socket(1)?);
    write_settings(SETTINGS)?;
    let saved = saved_anew(&first, &second);
    let resized = another_mode(&first, &second);
    let waited = |what: &str, done: &dyn Fn() -> bool| {
        let started = Instant::now();
        while !done() {
            if started.elapsed() >= SETTLE {
                return Err(format!("{what} within {} seconds", SETTLE.as_secs()));
            }
            sleep(POLL);
        }
        Ok(())
    };
    let recorded = |wanted: &str| {
        fs::read_to_string(BLACK_BOX).is_ok_and(|recording| recording.contains(wanted))
    };
    let eighth = session(
        bach,
        REREADING_RUN,
        Ending::Signal("INT"),
        NO_BUS,
        |child| {
            reach(&BEFORE_THE_SAVE, child)?;
            save_settings(&saved)?;
            reach(&AFTER_THE_SAVE, child)?;
            let own = modes_running(&read_state()?);
            if own.len() != 1 || own == [ASKED_OF_THE_LIT] {
                return Err(format!(
                    "the lit screen should run one mode of its own after the save, not {own:?}"
                ));
            }
            waited(
                "bach did not keep a copy of the settings it read again",
                &|| fs::read(KEPT).is_ok_and(|kept| holds(&kept, saved.as_bytes())),
            )?;
            let before = blobs()?;
            save_settings(&resized)?;
            waited(
                "bach did not give the lit screen the mode the settings it read again ask for",
                &|| read_state().is_ok_and(|state| modes_running(&state) == [ASKED_OF_THE_LIT]),
            )?;
            reach(&AFTER_THE_MODE, child)?;
            waited(
                "bach did not keep a copy of the settings that ask another mode of the lit screen",
                &|| fs::read(KEPT).is_ok_and(|kept| holds(&kept, resized.as_bytes())),
            )?;
            let started = Instant::now();
            while let Some(more) = blobs()?.checked_sub(before).filter(|more| *more > 0) {
                if started.elapsed() >= BLOBS_SETTLE {
                    return Err(format!(
                        "the graphics card holds {more} more blobs than before the lit screen changed its mode: {MODES_LEFT}"
                    ));
                }
                sleep(POLL);
            }
            let reads = || {
                fs::read_to_string(BLACK_BOX).map_or(0, |recording| {
                    recording.matches(READ_AGAIN_RECORDED).count()
                })
            };
            waited(
                "the black box does not hold the two settings files that bach read again",
                &|| reads() >= 2,
            )?;
            let reads_before = reads();
            let reread = bachctl(bach, &["config", "reload"])?;
            if !reread.starts_with(READ_AGAIN_ANSWER) {
                return Err(format!(
                    "bachctl config reload was not answered that the file is read again: {reread}"
                ));
            }
            waited(NOT_READ_AS_ASKED, &|| reads() > reads_before)?;
            save_settings(BROKEN_SAVE)?;
            waited(
                "bach did not write into its black box that it left a broken settings file alone",
                &|| recorded(NOT_TAKEN),
            )?;
            sleep(STEADY);
            reach(&AFTER_THE_BROKEN_SAVE, child)
        },
    );
    if let Ok(run) = &eighth
        && run.problem.is_none()
    {
        problems.extend(not_reread(&run.printed, &first));
        problems.extend(not_reread_as_asked(&run.printed));
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => problems.extend(rereading_misrecorded(&recording)),
            Err(error) => {
                problems.push(format!("cannot read the black box {BLACK_BOX}: {error}"));
            }
        }
        match fs::read(KEPT) {
            Ok(kept) if holds(&kept, resized.as_bytes()) => {}
            _ => problems.push(
                "the copy of the settings that worked is not the file bach read again, or a broken save replaced it"
                    .to_string(),
            ),
        }
    }
    problems.extend(ended(eighth, "a stop signal"));
    Ok(problems)
}

pub(super) const READ_AGAIN_ANSWER: &str = "the settings file is read again now;";
pub(super) const SHOWN_ON_TRIAL: &str = ": mode 800x600 (on trial)";
pub(super) const SHOWN_KEPT: &str = ": mode 800x600 (kept with bachctl)";
pub(super) fn commanded(bach: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    plug(&[(0, true), (1, false)])?;
    forget_layouts()?;
    forget(KEPT_CHANGES)?;
    write_settings(SETTINGS)?;
    let running = |wanted: &str| read_state().is_ok_and(|state| modes_running(&state) == [wanted]);
    let waited = |what: &str, within: Duration, done: &dyn Fn() -> bool| {
        let started = Instant::now();
        while !done() {
            if started.elapsed() >= within {
                return Err(format!("{what} within {} seconds", within.as_secs()));
            }
            sleep(POLL);
        }
        Ok(())
    };
    let ninth = session(
        bach,
        COMMANDED_RUN,
        Ending::Signal("INT"),
        NO_BUS,
        |child| {
            reach(&ONE_FOR_COMMANDS, child)?;
            let mut app = App::start(child)?;
            app.window_answered()?;
            seventeen_watch_one_after_another(bach)?;
            let watching = Watching::start(bach)?;
            let changed = bachctl(bach, &["output", "1", "mode", COMMANDED_MODE])?;
            if !changed.contains("unless `bachctl keep` keeps it") {
                return Err(format!(
                    "bachctl did not say that the change is on trial: {changed:?}"
                ));
            }
            let started = Instant::now();
            waited(
                "bach did not give the screen the mode bachctl asked for",
                SETTLE,
                &|| running(COMMANDED_MODE),
            )?;
            app.window_told(
                TRIAL_ROOM,
                "of the screen in its trial mode",
                Instant::now(),
            )?;
            let status = bachctl(bach, &["status"])?;
            if !status.contains("on trial: ") || !status.contains(": mode 800x600") {
                return Err(format!(
                    "bachctl status does not show the change on trial: {status:?}"
                ));
            }
            let told = state_told(bach)?;
            let on_trial = says(&told, "/trial/number", 1)
                && says(&told, "/monitors/0/shows/mode/width", 800)
                && says(&told, "/monitors/0/settings/0/value", "800x600")
                && says(&told, "/monitors/0/settings/0/from", "trial");
            if !on_trial {
                return Err(format!(
                    "bachctl state does not tell the change on trial: {told}"
                ));
            }
            let shown = bachctl(bach, &["config", "show"])?;
            if !shown_as(&shown, SHOWN_ON_TRIAL) {
                return Err(format!(
                    "bachctl config show does not show the mode on trial: {shown:?}"
                ));
            }
            sleep(
                TRIAL
                    .saturating_sub(started.elapsed())
                    .saturating_sub(STEADY),
            );
            if !running(COMMANDED_MODE) {
                return Err("bach put the change back before its 15 seconds were over".to_string());
            }
            waited(
                "bach did not put back the change that was not kept",
                SETTLE,
                &|| running(OWN_MODE),
            )?;
            app.window_told(
                ROOM_OF_A_SCREEN,
                "of the screen back in its own mode",
                Instant::now(),
            )?;
            watching.told_the_trial()?;
            app.stop()?;
            bachctl(bach, &["output", "1", "mode", COMMANDED_MODE])?;
            let kept = bachctl(bach, &["keep"])?;
            if !kept.contains(COMMAND_KEPT) {
                return Err(format!(
                    "bachctl keep did not say that the change is kept: {kept:?}"
                ));
            }
            waited(
                "bach did not give the screen the mode bachctl asked for a second time",
                SETTLE,
                &|| running(COMMANDED_MODE),
            )?;
            sleep(TRIAL + STEADY);
            if !running(COMMANDED_MODE) {
                return Err("bach put back a change that was kept".to_string());
            }
            let told = state_told(bach)?;
            let kept = says(&told, "/trial", serde_json::Value::Null)
                && says(&told, "/monitors/0/settings/0/from", "kept")
                && says(&told, "/session/locked", false);
            if !kept {
                return Err(format!(
                    "bachctl state does not tell the kept change: {told}"
                ));
            }
            let shown = bachctl(bach, &["config", "show"])?;
            if !shown_as(&shown, SHOWN_KEPT) {
                return Err(format!(
                    "bachctl config show does not show the mode as kept: {shown:?}"
                ));
            }
            match bachctl(bach, &["output", "1", "mode", "333x333"]) {
                Err(refused)
                    if refused.contains("refused: the monitor of place 1 has no mode 333x333") => {}
                other => {
                    return Err(format!(
                        "bachctl was not refused a mode the monitor lacks: {other:?}"
                    ));
                }
            }
            a_tried_scale_is_no_guess(bach)?;
            the_doctor_knows_the_running_bach(bach)
        },
    );
    if let Ok(run) = &ninth
        && run.problem.is_none()
    {
        if !run.printed.contains(NOT_KEPT) {
            problems
                .push("bach did not say that it put back a change that was not kept".to_string());
        }
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => problems.extend(commands_misrecorded(&recording)),
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
    }
    problems.extend(ended(ninth, "a stop signal"));
    Ok(problems)
}

pub(super) fn a_tried_scale_is_no_guess(bach: &Path) -> Result<(), String> {
    let until_told = |path: &str, wanted: serde_json::Value| {
        let started = Instant::now();
        loop {
            let told = state_told(bach)?;
            if says(&told, path, wanted.clone()) {
                return Ok(());
            }
            if started.elapsed() >= SETTLE {
                return Err(format!(
                    "bachctl state did not say {wanted} at {path} within {} seconds: {told}",
                    SETTLE.as_secs()
                ));
            }
            sleep(POLL);
        }
    };
    bachctl(bach, &["output", "1", "scale", "2"])?;
    until_told("/monitors/0/shows/scale_percent", 200.into())?;
    plug(&[(0, false)])?;
    until_told("/monitors/0/plugged", false.into())?;
    bachctl(bach, &["revert"])?;
    let shown = bachctl(bach, &["config", "show"])?;
    if !shown_as(&shown, SHOWN_KEPT) || shown.contains("scale 2 ") {
        return Err(format!(
            "bachctl config show tells a scale that was only tried, or not the kept mode: {shown:?}"
        ));
    }
    plug(&[(0, true)])?;
    until_told("/monitors/0/shows/mode/width", 800.into())
}

pub(super) fn kept_across_a_restart(bach: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    if fs::metadata(KEPT_CHANGES).is_err() {
        return Ok(vec![format!(
            "bach did not write the change kept with bachctl to {KEPT_CHANGES}"
        )]);
    }
    let running = |wanted: &str| read_state().is_ok_and(|state| modes_running(&state) == [wanted]);
    let settled = |wanted: &'static str| {
        let started = Instant::now();
        while !running(wanted) {
            if started.elapsed() >= SETTLE {
                return Err(format!(
                    "the screen did not get {wanted} within {} seconds",
                    SETTLE.as_secs()
                ));
            }
            sleep(POLL);
        }
        Ok(())
    };
    let again = session(bach, KEPT_RUN, Ending::Signal("INT"), NO_BUS, |child| {
        reach(&ONE_FOR_COMMANDS, child)?;
        settled(COMMANDED_MODE).map_err(|why| {
            format!("bach did not bring back the change kept with bachctl after a restart: {why}")
        })?;
        let status = bachctl(bach, &["status"])?;
        if !status.contains(": mode 800x600") || status.contains("on trial: ") {
            return Err(format!(
                "bachctl status does not show the kept change after a restart, and no trial: {status:?}"
            ));
        }
        Ok(())
    });
    problems.extend(ended(again, "a stop signal"));
    let safe = session_told(
        bach,
        &["--safe-mode"],
        &[],
        KEPT_RUN,
        Ending::Signal("INT"),
        NO_BUS,
        |child| {
            reach(&ONE_FOR_COMMANDS, child)?;
            settled(OWN_MODE).map_err(|why| {
                format!("bach in safe mode did not ignore the change kept with bachctl: {why}")
            })
        },
    );
    problems.extend(ended(safe, "a stop signal"));
    Ok(problems)
}

pub(super) fn recorded(line: &str) -> Option<&str> {
    let (body, _) = line.rsplit_once(" #")?;
    let mut fields = body.splitn(3, ' ');
    fields.next()?;
    fields.next()?;
    fields.next()
}

pub(super) fn hold(lock: &Path) -> Result<fs::File, String> {
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock)
        .map_err(|e| format!("cannot open {}: {e}", lock.display()))?;
    file.lock()
        .map_err(|e| format!("cannot lock {}: {e}", lock.display()))?;
    Ok(file)
}

pub(super) fn write_settings(text: &str) -> Result<(), String> {
    let folder = Path::new(SETTINGS_HOME).join("bach");
    fs::create_dir_all(&folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let file = folder.join("config.kdl");
    fs::write(&file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

pub(super) fn save_settings(text: &str) -> Result<(), String> {
    let folder = Path::new(SETTINGS_HOME).join("bach");
    let (new, file) = (folder.join("config.kdl.new"), folder.join("config.kdl"));
    fs::write(&new, text).map_err(|e| format!("cannot write {}: {e}", new.display()))?;
    fs::rename(&new, &file).map_err(|e| format!("cannot put {} in place: {e}", file.display()))
}

pub(super) fn forget_layouts() -> Result<(), String> {
    forget(LAYOUTS)
}

pub(super) fn forget(path: &str) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("cannot remove {path}: {error}")),
    }
}

pub fn shaping(first: &str, second: &str) -> String {
    format!(
        "{SETTINGS}\nname \"big\" \"port:{first}\"\noutput \"big\" {{ scale 1.5 }}\noutput \"port:{second}\" {{\n    turned right\n    flipped yes\n}}\n"
    )
}

pub fn mirroring(first: &str, second: &str) -> String {
    format!(
        "{SETTINGS}\noutput \"port:{second}\" {{\n    mirror \"port:{first}\"\n    turned right\n}}\n"
    )
}

pub fn asking(first: &str, second: &str, third: &str) -> String {
    format!(
        "{SETTINGS}\noutput \"port:{first}\" {{ screen off }}\noutput \"port:{second}\" {{\n    mode \"800x600\"\n    position x=1024 y=0\n}}\noutput \"port:{third}\" {{\n    mode \"1234x567\"\n    position x=0 y=0\n}}\n"
    )
}

pub fn saved_anew(first: &str, second: &str) -> String {
    format!(
        "{NO_MANAGER}\noutput \"port:{first}\" {{ screen off }}\noutput \"port:{second}\" {{ turned right }}\n"
    )
}

pub fn another_mode(first: &str, second: &str) -> String {
    format!(
        "{NO_MANAGER}\noutput \"port:{first}\" {{ screen off }}\noutput \"port:{second}\" {{\n    turned right\n    mode \"{ASKED_OF_THE_LIT}\"\n}}\n"
    )
}

pub(super) fn kept_copy() -> Vec<u8> {
    fs::read(KEPT).unwrap_or_default()
}

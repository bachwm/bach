use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::Instant;

use super::{
    App, BLACK_BOX, Ending, KEPT_WITHIN, NO_BUS, OWN_MODE, POLL, QUICK, SETTINGS, SETTLE, Step,
    bachctl, desktop_told, ended, forget_layouts, modes_running, parse_state, plug, reach,
    read_state, session, write_settings,
};

const RUN: u64 = 60;
const ALONE: Step = Step {
    what: "bach starts with the first screen and a profile for it alone",
    changes: &[],
    moves: &[],
    lit: Some(&[0]),
};
const HALF_A_DOCK: Step = Step {
    what: "a dock brings the first of its two screens",
    changes: &[(1, true)],
    moves: &[],
    lit: Some(&[0, 1]),
};
const DOCKED: Step = Step {
    what: "the dock's second screen is there and the profile switches the first screen off",
    changes: &[(2, true)],
    moves: &[],
    lit: Some(&[1, 2]),
};
const UNDOCKED: Step = Step {
    what: "the dock is gone and the profile for the first screen alone is back",
    changes: &[(1, false), (2, false)],
    moves: &[],
    lit: Some(&[0]),
};
const ROOM: (u32, u32) = (819, 614);
const DOCK_MODE: &str = "800x600";
const TOLD: [&str; 3] = [
    "screen profile: \"On the go\"\n",
    "screen profile: none fits\n",
    "screen profile: \"At the dock\"\n",
];
const HERE: &str = "Kept here";
const SAVED: &str = "screen profile: \"Kept here\"\n";
const AUTOMATIC: &str = "screen profile: none, as chosen with --automatic\n";
const WHOLE: (u32, u32) = (1024, 768);
const LEFT: &str = "1 at 0,0 819x614 scale 1.25";

pub fn docking(first: &str, second: &str, third: &str) -> String {
    format!(
        "{SETTINGS}\noutput \"port:{second}\" {{ turned right }}\nprofile \"On the go\" {{\n    output \"port:{first}\" {{ scale 1.25 }}\n}}\nprofile \"At the dock\" {{\n    output \"port:{first}\" {{ screen off }}\n    output \"port:{second}\" {{\n        mode \"{DOCK_MODE}\"\n        position x=1024 y=0\n    }}\n    output \"port:{third}\" {{ position x=0 y=0 }}\n}}\n"
    )
}

fn told(bach: &Path, wanted: &str) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let shown = bachctl(bach, &["config", "show"])?;
        if shown.contains(wanted) {
            return Ok(());
        }
        if started.elapsed() >= SETTLE {
            return Err(format!(
                "`bachctl config show` does not say {wanted:?}:\n{shown}"
            ));
        }
        sleep(POLL);
    }
}

fn runs(wanted: &[&str]) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let mut modes = modes_running(&read_state()?);
        modes.sort();
        if modes == wanted {
            return Ok(());
        }
        if started.elapsed() >= SETTLE {
            return Err(format!(
                "the screens run at {modes:?} and not at {wanted:?}"
            ));
        }
        sleep(POLL);
    }
}

fn saved(bach: &Path, app: &mut App) -> Result<(), String> {
    bachctl(bach, &["profile", "save", HERE])?;
    told(bach, SAVED)?;
    let since = Instant::now();
    bachctl(bach, &["profile", "use", "--automatic"])?;
    told(bach, AUTOMATIC)?;
    app.window_told(WHOLE, "of a screen without a profile", since)?;
    bachctl(bach, &["revert"])?;
    told(bach, SAVED)?;
    let shown = bachctl(bach, &["profile", "show", HERE])?;
    if !shown.contains("scale 1.25") {
        return Err(format!(
            "`bachctl profile show` leaves out the scale of the screen:\n{shown}"
        ));
    }
    bachctl(bach, &["profile", "use", "--automatic"])?;
    bachctl(bach, &["keep"])?;
    told(bach, AUTOMATIC)?;
    bachctl(bach, &["profile", "use", HERE])?;
    bachctl(bach, &["keep"])?;
    told(bach, SAVED)?;
    bachctl(bach, &["profile", "delete", HERE])?;
    told(bach, TOLD[0])
}

pub fn misrecorded(recording: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut lines = recording.lines();
    for wanted in [
        " profile 1 of 2 is in use #",
        " profile none is in use #",
        " profile 2 of 2 is in use #",
        " profile 1 of 2 is in use #",
        " profile one is saved #",
        " profile 3 of 3 is in use #",
        " profile none is in use #",
        " profile 3 of 3 is in use #",
        " profile a saved one is deleted #",
        " profile 1 of 2 is in use #",
    ] {
        if !lines.any(|line| line.contains(wanted)) {
            problems.push(format!(
                "the black box does not record{wanted:?} in its order"
            ));
        }
    }
    if ["On the go", "At the dock", HERE, "port:"]
        .iter()
        .any(|name| recording.contains(name))
    {
        problems.push("the black box holds the name of a profile or a monitor".to_string());
    }
    problems
}

pub fn docked(bach: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    let sockets = parse_state(&read_state()?);
    let names: Vec<&str> = sockets
        .connectors
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let [first, second, third, ..] = names.as_slice() else {
        return Err("the card has fewer than three connectors".to_string());
    };
    write_settings(&docking(first, second, third))?;
    let run = session(bach, RUN, Ending::Signal("INT"), NO_BUS, |child| {
        reach(&ALONE, child)?;
        told(bach, TOLD[0])?;
        let mut app = App::start(child)?;
        let born = app.born;
        app.window_told(ROOM, "of a screen at the scale of its profile", born)?;
        plug(HALF_A_DOCK.changes)?;
        reach(&HALF_A_DOCK, child)?;
        told(bach, TOLD[1])?;
        runs(&[OWN_MODE, OWN_MODE])?;
        plug(DOCKED.changes)?;
        reach(&DOCKED, child)?;
        told(bach, TOLD[2])?;
        told(bach, "turned right (from the settings)")?;
        runs(&[OWN_MODE, DOCK_MODE])?;
        app.answered(DOCKED.what)?;
        plug(UNDOCKED.changes)?;
        sleep(QUICK);
        reach(&UNDOCKED, child)?;
        told(bach, TOLD[0])?;
        app.answered(UNDOCKED.what)?;
        saved(bach, &mut app)?;
        app.stop()?;
        let started = Instant::now();
        while fs::read_to_string(BLACK_BOX)
            .map_or(true, |recording| !misrecorded(&recording).is_empty())
            && started.elapsed() < KEPT_WITHIN
        {
            sleep(POLL);
        }
        Ok(())
    });
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        if desktop_told(&run.printed) != Some(LEFT) {
            problems.push(
                "bach did not give the first screen the scale of its profile after the dock was gone"
                    .to_string(),
            );
        }
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => problems.extend(misrecorded(&recording)),
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_with_profiles_are_ones_that_bach_reads() {
        let text = docking("Virtual-1", "Virtual-2", "Virtual-3");
        assert!(
            text.contains(
                "profile \"At the dock\" {\n    output \"port:Virtual-1\" { screen off }\n"
            )
        );
        assert_eq!(text.matches('{').count(), text.matches('}').count());
    }

    #[test]
    fn the_black_box_must_name_each_profile_by_its_number_in_order() {
        let texts = [
            "1 of 2 is in use",
            "none is in use",
            "2 of 2 is in use",
            "1 of 2 is in use",
            "one is saved",
            "3 of 3 is in use",
            "none is in use",
            "3 of 3 is in use",
            "a saved one is deleted",
            "1 of 2 is in use",
        ];
        let lines = |texts: &[&str]| -> String {
            texts
                .iter()
                .map(|text| format!("1 1 profile {text} #a\n"))
                .collect()
        };
        let good = lines(&texts);
        assert_eq!(misrecorded(&good), Vec::<String>::new());
        assert_eq!(misrecorded(&lines(&texts[..9])).len(), 1);
        for name in ["At the dock", HERE] {
            let named = format!("{good}5 5 profile {name} #e\n");
            assert_eq!(misrecorded(&named).len(), 1);
        }
        assert_eq!(misrecorded("").len(), 10);
    }
}

use std::path::Path;
use std::thread::sleep;
use std::time::Instant;

use super::{BACH_WM_RUN, SEEN_WITHIN, UNMANAGED, in_control, last_size};
use crate::guest::{
    App, Ending, KEPT_CHANGES, NO_BUS, POLL, Step, bachctl, ended, forget, forget_layouts,
    parse_state, plug, reach, read_state, say, says, session, state_told, write_settings,
};

const LIT: Step = Step {
    what: "three screens are lit and no window manager is there yet",
    changes: &[],
    moves: &[],
    lit: Some(&[0, 1, 2]),
};
const PULLED: Step = Step {
    what: "the main screen is pulled out",
    changes: &[(2, false)],
    moves: &[],
    lit: Some(&[0, 1]),
};
const BACK: Step = Step {
    what: "the main screen is plugged in again",
    changes: &[(2, true)],
    moves: &[],
    lit: Some(&[0, 1, 2]),
};
const ON_THE_FIRST: (u32, u32) = (1000, 744);
const ON_THE_THIRD: (u32, u32) = (616, 456);
const ON_THE_SECOND: (u32, u32) = (776, 576);

pub fn settings(second: &str, third: &str, program: &Path) -> String {
    format!(
        "version 1\nwindow-manager \"{}\"\nmain-screen \"port:{third}\" \"port:{second}\"\noutput \"port:{second}\" {{ mode \"800x600\" }}\noutput \"port:{third}\" {{ mode \"640x480\" }}\n",
        program.display()
    )
}

fn sized(app: &App, wanted: (u32, u32), what: &str) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let told = last_size(app)?;
        if told == Some(wanted) {
            say(&format!("vm-guest: {what}"));
            return Ok(());
        }
        if started.elapsed() >= SEEN_WITHIN {
            return Err(format!(
                "within {} s it was not true that {what}: its size was {told:?} and not {wanted:?}",
                SEEN_WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
}

fn is_place(bach: &Path, place: u32) -> Result<(), String> {
    let wanted = format!("main screen: place {place}\n");
    let started = Instant::now();
    loop {
        let shown = bachctl(bach, &["status"])?;
        if shown.contains(&wanted) {
            return Ok(());
        }
        if started.elapsed() >= SEEN_WITHIN {
            return Err(format!("bachctl status does not say {wanted:?}:\n{shown}"));
        }
        sleep(POLL);
    }
}

fn chooses_the_first(bach: &Path) -> Result<(), String> {
    let changed = bachctl(bach, &["output", "1", "main", "yes"])?;
    if !changed.contains("unless `bachctl keep` keeps it") {
        return Err(format!(
            "bachctl did not say that the main screen is on trial: {changed:?}"
        ));
    }
    bachctl(bach, &["keep"])?;
    is_place(bach, 1)?;
    let told = state_told(bach)?;
    let first = told.pointer("/monitors/0/id").cloned();
    if first.is_some_and(|id| says(&told, "/main/id", id)) && says(&told, "/main/chosen", true) {
        return Ok(());
    }
    Err(format!(
        "bachctl state does not tell the main screen that was chosen: {told}"
    ))
}

pub fn takes_the_workspaces(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, true), (2, true)])?;
    forget_layouts()?;
    forget(KEPT_CHANGES)?;
    let sockets = parse_state(&read_state()?);
    let names: Vec<&str> = sockets
        .connectors
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let [_, second, third, ..] = names.as_slice() else {
        return Err("the card has fewer than three connectors".to_string());
    };
    write_settings(UNMANAGED)?;
    let text = settings(second, third, &bach.with_file_name("bach-wm"));
    let run = session(bach, BACH_WM_RUN, Ending::Signal("INT"), NO_BUS, |child| {
        reach(&LIT, child)?;
        write_settings(&text)?;
        in_control(bach, None)?;
        is_place(bach, 3)?;
        let mut app = App::start(child)?;
        sized(
            &app,
            ON_THE_THIRD,
            "the first window opened on the main screen",
        )?;
        plug(PULLED.changes)?;
        reach(&PULLED, child)?;
        sized(
            &app,
            ON_THE_SECOND,
            "the window of the main screen went to the one named next",
        )?;
        is_place(bach, 2)?;
        plug(BACK.changes)?;
        reach(&BACK, child)?;
        sized(&app, ON_THE_THIRD, "the window came back to its screen")?;
        app.answered(BACK.what)?;
        chooses_the_first(bach)?;
        plug(PULLED.changes)?;
        reach(&PULLED, child)?;
        sized(
            &app,
            ON_THE_FIRST,
            "the window went to the main screen that bachctl named",
        )?;
        plug(BACK.changes)?;
        reach(&BACK, child)?;
        sized(&app, ON_THE_THIRD, "the window came back once more")?;
        app.stop()
    });
    plug(&[(1, false), (2, false)])?;
    forget(KEPT_CHANGES)?;
    Ok(ended(run, "a stop signal"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_name_the_third_screen_and_then_the_second() {
        let text = settings("Virtual-2", "Virtual-3", Path::new("/run/bach-wm"));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                "version 1",
                "window-manager \"/run/bach-wm\"",
                "main-screen \"port:Virtual-3\" \"port:Virtual-2\"",
                "output \"port:Virtual-2\" { mode \"800x600\" }",
                "output \"port:Virtual-3\" { mode \"640x480\" }",
            ]
        );
    }
}

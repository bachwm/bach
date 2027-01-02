use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::keyboard::Keyboard;
use super::{
    Ending, NO_BUS, ONE_FOR_COMMANDS, POLL, RUNTIME, SETTLE, SOCKET, TRIAL, bachctl, ended, finish,
    listening, reach, say, says, session, state_told,
};

const NAME: &str = "bach-settings";
const RUN: u64 = 60;
const TURNS_AND_APPLIES: [&str; 5] = ["105", "28", "1", "105", "28"];
const AGAIN_AFTER: Duration = Duration::from_secs(3);
const OTHER_ANSWER: [&str; 1] = ["15"];
const ENTER: [&str; 1] = ["28"];
const OPENS_THE_PROFILES: [&str; 6] = ["15", "15", "15", "15", "15", "28"];
const NEW_PROFILE: [&str; 2] = ["108", "28"];
const NAMED: [&str; 2] = ["30", "28"];
const CALLED: &str = "a";
const OPENS_THEM_AGAIN: [&str; 1] = ["28"];
const DELETES: [&str; 2] = ["103", "28"];
const SURE: [&str; 2] = ["15", "28"];
const CLOSES: [&str; 3] = ["125", "42", "16"];
const ENDS_WITHIN: Duration = Duration::from_secs(5);
const SCALED: [&str; 4] = ["output", "1", "scale", "1.25"];

struct Window(Child);

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn opened(bach: &Path) -> Result<Window, String> {
    let program = bach.with_file_name(NAME);
    Command::new(&program)
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .env("WAYLAND_DISPLAY", SOCKET)
        .env("BACH_SOCKET", format!("{RUNTIME}/bach-{SOCKET}.sock"))
        .stdin(Stdio::null())
        .spawn()
        .map(Window)
        .map_err(|e| format!("cannot start {}: {e}", program.display()))
}

fn on_trial(told: &Value) -> bool {
    told.pointer("/trial/number").is_some_and(Value::is_number)
}

fn becomes(bach: &Path, what: &str, done: impl Fn(&Value) -> bool) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let told = state_told(bach)?;
        if done(&told) {
            return Ok(());
        }
        if started.elapsed() >= SETTLE {
            return Err(format!("{NAME}: {what} did not happen in time: {told}"));
        }
        sleep(POLL);
    }
}

fn saves_a_profile(bach: &Path, keyboard: &mut Keyboard) -> Result<(), String> {
    let mut types = |all: &[&[&str]]| -> Result<(), String> {
        for keys in all {
            sleep(POLL.saturating_mul(4));
            keyboard.press(keys)?;
        }
        Ok(())
    };
    types(&[&OPENS_THE_PROFILES, &NEW_PROFILE, &NAMED])?;
    becomes(bach, "saving a profile", |told| {
        says(told, "/profiles/in_use", CALLED)
    })?;
    say("vm-guest: the settings window saved a profile");
    types(&[&OPENS_THEM_AGAIN, &DELETES, &SURE])?;
    becomes(bach, "deleting the profile", |told| {
        says(told, "/profiles/all", Vec::<Value>::new())
    })?;
    say("vm-guest: the settings window deleted the profile");
    Ok(())
}

pub fn settings_window(bach: &Path) -> Result<Vec<String>, String> {
    let run = session(bach, RUN, Ending::Signal("INT"), NO_BUS, |child| {
        reach(&ONE_FOR_COMMANDS, child)?;
        listening(child, "before it took Wayland clients")?;
        bachctl(bach, &SCALED)?;
        bachctl(bach, &["keep"])?;
        let mut window = opened(bach)?;
        let tried = || state_told(bach).is_ok_and(|told| on_trial(&told));
        let mut keyboard = Keyboard::heard_by_pressing(&TURNS_AND_APPLIES, AGAIN_AFTER, tried)
            .map_err(|why| format!("{NAME} asked Bach for no change: {why}"))?;
        let asked = Instant::now();
        say("vm-guest: the settings window put a change on trial");
        sleep(POLL.saturating_mul(4));
        keyboard.press(&ENTER)?;
        becomes(bach, "putting the change back", |told| !on_trial(told))?;
        if asked.elapsed() >= TRIAL {
            return Err(format!("{NAME} did not put the change back, its time did"));
        }
        say("vm-guest: the settings window put the change back");
        sleep(POLL.saturating_mul(4));
        keyboard
            .press_until(&TURNS_AND_APPLIES, AGAIN_AFTER, || {
                state_told(bach).map(|told| on_trial(&told))
            })
            .map_err(|why| format!("{NAME}: the second trial did not happen: {why}"))?;
        sleep(POLL.saturating_mul(4));
        keyboard.press(&OTHER_ANSWER)?;
        keyboard.press(&ENTER)?;
        becomes(bach, "keeping the change", |told| {
            !on_trial(told)
                && says(told, "/monitors/0/settings/0/from", "kept")
                && says(told, "/monitors/0/settings/1/from", "kept")
        })?;
        say("vm-guest: the settings window kept a change");
        saves_a_profile(bach, &mut keyboard)?;
        keyboard.press(&CLOSES)?;
        let status = finish(&mut window.0, Instant::now() + ENDS_WITHIN)
            .map_err(|_| format!("{NAME} did not end when its window was closed"))?;
        if !status.success() {
            return Err(format!(
                "{NAME} failed when its window was closed: {status}"
            ));
        }
        Ok(())
    });
    Ok(ended(run, "a stop signal"))
}

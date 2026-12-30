use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bach_config::power;
use bach_power::buses::Buses;
use bach_power::serve::{Surroundings, serve};
use bach_power::works;
use wayland_client::Connection;

const USAGE: &str = "usage: bach-power\n       bach-power check [FILE]\n       bach-power works\n\nPuts the computer to sleep when nobody uses it, and warns when the battery runs low, as ~/.config/bach/power.kdl says, until Bach ends. Start it from wm.kdl with `autostart \"bach-power\"`. `check` reads FILE, or that file, and says what is wrong with it. `works` says what this computer can do of all that, one word and its answer in each line.";

fn say(line: &str) {
    let _ = writeln!(std::io::stderr().lock(), "bach-power: {line}");
}

fn tell(line: &str) {
    let _ = writeln!(std::io::stdout().lock(), "{line}");
}

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-power") {
        return ended;
    }
    let mut words = std::env::args_os().skip(1);
    let config = bach_file::of_settings(|name| std::env::var_os(name));
    let path = config.map(|config| config.join("bach/power.kdl"));
    match (words.next(), words.next(), words.next()) {
        (None, ..) => {}
        (Some(word), file, None) if word == "check" => {
            let path = file.map(PathBuf::from).or(path);
            return match bach_file::checked(path.as_deref(), power::read) {
                Ok(fine) => {
                    tell(&fine);
                    ExitCode::SUCCESS
                }
                Err(problems) => {
                    problems.iter().for_each(|problem| tell(problem));
                    ExitCode::FAILURE
                }
            };
        }
        (Some(word), None, None) if word == "works" => {
            let uid = rustix::process::getuid().as_raw();
            tell(&works::told(
                Path::new(works::CLASSES),
                Path::new(works::PROCESSES),
                &Buses::default(),
                uid,
            ));
            return ExitCode::SUCCESS;
        }
        _ => {
            say(USAGE);
            return ExitCode::from(2);
        }
    }
    let served = Connection::connect_to_env()
        .map_err(|error| format!("cannot reach Bach: {error}"))
        .and_then(|wayland| serve(&wayland, Surroundings::real(path, say)));
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            say(&why);
            ExitCode::FAILURE
        }
    }
}

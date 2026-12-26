use std::io::Write;
use std::process::ExitCode;

const USAGE: &str = "usage: bach-logout\n\nShows a menu to lock the screen, log out, sleep, restart or shut down. Everything but lock and sleep asks the open apps to close first and waits for them.";

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-logout") {
        return ended;
    }
    let mut err = std::io::stderr();
    if std::env::args_os().len() > 1 {
        let _ = writeln!(err, "{USAGE}");
        return ExitCode::from(2);
    }
    match bach_logout::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            let _ = writeln!(err, "bach-logout: {why}");
            ExitCode::FAILURE
        }
    }
}

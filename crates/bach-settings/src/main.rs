use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-settings") {
        return ended;
    }
    match bach_settings::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "bach-settings: {why}");
            ExitCode::FAILURE
        }
    }
}

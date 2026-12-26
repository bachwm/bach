mod told;

use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-screenshot") {
        return ended;
    }
    match bach_screenshot::run(told::windows) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "bach-screenshot: {why}");
            ExitCode::FAILURE
        }
    }
}

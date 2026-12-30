use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-screenshot") {
        return ended;
    }
    match bach_screenshot::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "bach-screenshot: {why}");
            ExitCode::FAILURE
        }
    }
}

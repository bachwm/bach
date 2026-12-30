use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-tablet") {
        return ended;
    }
    match bach_screenshot::chooses() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "bach-tablet: {why}");
            ExitCode::FAILURE
        }
    }
}

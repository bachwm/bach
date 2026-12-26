use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach") {
        return ended;
    }
    bach_core::run()
}

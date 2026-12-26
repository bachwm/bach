use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-lock") {
        return ended;
    }
    bach_lock::locks()
}

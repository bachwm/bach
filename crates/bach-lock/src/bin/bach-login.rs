use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-login") {
        return ended;
    }
    bach_lock::logs_in()
}

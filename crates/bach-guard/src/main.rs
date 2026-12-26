use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-guard") {
        return ended;
    }
    bach_guard::run()
}

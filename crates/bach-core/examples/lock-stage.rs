use std::process::ExitCode;

fn main() -> ExitCode {
    bach_core::lock_stage("stage-guard", "../bach-lock")
}

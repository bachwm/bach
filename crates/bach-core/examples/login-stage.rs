use std::process::ExitCode;

fn main() -> ExitCode {
    bach_core::login_stage("stage-guard", "../bach-login")
}

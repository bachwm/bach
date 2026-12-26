mod board;
mod clock;
mod entry;
mod events;
mod files;
mod front;
mod lines;
mod lock;
mod login;
pub mod look;
mod program;
mod screens;
mod talk;
mod typing;
mod wall;

use std::env;
use std::ffi::CStr;
use std::io::{self, Write};
use std::os::fd::OwnedFd;
use std::process::ExitCode;

use rustix::process::{DumpableBehavior, set_dumpable_behavior};

pub use lock::serves;
pub use login::serves as serves_a_login;

pub fn locks() -> ExitCode {
    runs(c"bach-lock", "BACH_LOCK_LINE", |line| {
        serves(line, |name| env::var_os(name))
    })
}

pub fn logs_in() -> ExitCode {
    runs(c"bach-login", "BACH_LOGIN_LINE", |line| {
        serves_a_login(line, |name| env::var_os(name))
    })
}

fn runs(
    name: &CStr,
    line_named_by: &str,
    serves: impl FnOnce(OwnedFd) -> Result<(), String>,
) -> ExitCode {
    let _ = rustix::thread::set_name(name);
    let _ = set_dumpable_behavior(DumpableBehavior::NotDumpable);
    match lines::handed(line_named_by).and_then(serves) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            let _ = writeln!(io::stderr(), "{}: {why}", name.to_string_lossy());
            ExitCode::FAILURE
        }
    }
}

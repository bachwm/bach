use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::keyboard::Keyboard;
use super::{RUNTIME, SOCKET, finish, say};

const NAME: &str = "bach-logout";
const L: [&str; 1] = ["38"];
const AGAIN_AFTER: Duration = Duration::from_secs(3);
const ENDS_WITHIN: Duration = Duration::from_secs(10);

pub(super) fn picks_logout(bach: &Path) -> Result<(), String> {
    let program = bach.with_file_name(NAME);
    let menu = Command::new(&program)
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .env("WAYLAND_DISPLAY", SOCKET)
        .env("BACH_SOCKET", format!("{RUNTIME}/bach-{SOCKET}.sock"))
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", program.display()))?;
    let menu = RefCell::new(menu);
    let ended = || {
        let ended = menu.borrow_mut().try_wait();
        ended
            .map(|ended| ended.is_some())
            .map_err(|e| e.to_string())
    };
    let heard =
        Keyboard::plugged().and_then(|mut keyboard| keyboard.press_until(&L, AGAIN_AFTER, ended));
    if let Err(why) = heard {
        let _ = menu.borrow_mut().kill();
        let _ = menu.borrow_mut().wait();
        return Err(format!("{NAME} did not log out at L: {why}"));
    }
    let status = finish(&mut menu.borrow_mut(), Instant::now() + ENDS_WITHIN)?;
    if !status.success() {
        return Err(format!("{NAME} did not log out at L: {status}"));
    }
    let _ = fs::remove_file(format!("{RUNTIME}/{NAME}-{SOCKET}.lock"));
    say("vm-guest: the logout menu ended the session");
    Ok(())
}

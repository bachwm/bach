use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::keyboard::Keyboard;
use super::mouse::Mouse;
use super::{
    Ending, NO_BUS, ONE_FOR_COMMANDS, RUNTIME, SOCKET, bachctl, ended, finish, listening, png_size,
    reach, say, says, session, state_told,
};

const NAME: &str = "bach-screenshot";
const TABLET: &str = "bach-tablet";
const HOME: &str = "/tmp/bach-shots-of-the-tool";
const RUN: u64 = 30;
const M: [&str; 1] = ["50"];
const ENTER: [&str; 1] = ["28"];
const ESCAPE: [&str; 1] = ["1"];
const AGAIN_AFTER: Duration = Duration::from_secs(3);
const ENDS_WITHIN: Duration = Duration::from_secs(10);
const BEGINS_WITHIN: Duration = Duration::from_secs(10);
const LOOKS_EVERY: Duration = Duration::from_millis(50);
const SCALED: [&str; 4] = ["output", "1", "scale", "1.25"];
const WHOLE: (u32, u32) = (1024, 768);

struct Tool(Child);

impl Drop for Tool {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn started(bach: &Path, name: &str) -> Result<Tool, String> {
    let program = bach.with_file_name(name);
    Command::new(&program)
        .env("HOME", HOME)
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .env("WAYLAND_DISPLAY", SOCKET)
        .env("BACH_SOCKET", format!("{RUNTIME}/bach-{SOCKET}.sock"))
        .env_remove("XDG_CONFIG_HOME")
        .stdin(Stdio::null())
        .spawn()
        .map(Tool)
        .map_err(|e| format!("cannot start {}: {e}", program.display()))
}

fn taken() -> Vec<PathBuf> {
    let folder = Path::new(HOME).join("Pictures/Screenshots");
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    files.map(|file| file.path()).collect()
}

fn its_socket() -> Option<u64> {
    let socket = fs::metadata(format!("{RUNTIME}/{NAME}-{SOCKET}.sock"));
    socket.ok().map(|socket| socket.ino())
}

fn picking_after(bach: &Path, before: Option<u64>) -> Result<Tool, String> {
    let until = Instant::now() + BEGINS_WITHIN;
    let mut tool = started(bach, NAME)?;
    while Instant::now() < until {
        let now = its_socket();
        if now.is_some() && now != before {
            return Ok(tool);
        }
        if tool.0.try_wait().map_err(|e| e.to_string())?.is_some() {
            tool = started(bach, NAME)?;
        }
        std::thread::sleep(LOOKS_EVERY);
    }
    Err(format!("a second {NAME} did not begin to pick"))
}

fn is_whole(path: &Path) -> bool {
    let size = fs::read(path).ok().and_then(|bytes| png_size(&bytes));
    size == Some(WHOLE)
}

fn chooses_where_the_pen_draws(bach: &Path, keyboard: &mut Keyboard) -> Result<(), String> {
    let _pen = Mouse::as_a_pen()?;
    let mut picker = started(bach, TABLET)?;
    let has_the_monitor = |kept: bool| {
        state_told(bach).is_ok_and(|told| {
            says(&told, "/tablets/area/monitor", 1) && says(&told, "/tablets/kept", kept)
        })
    };
    keyboard
        .press_until(&M, AGAIN_AFTER, || Ok(has_the_monitor(false)))
        .map_err(|why| format!("{TABLET} chose no monitor: {why}"))?;
    keyboard.press(&ENTER)?;
    let status = finish(&mut picker.0, Instant::now() + ENDS_WITHIN)
        .map_err(|_| format!("{TABLET} did not end at Enter"))?;
    if !status.success() || !has_the_monitor(true) {
        return Err(format!("{TABLET} did not keep the monitor: {status}"));
    }
    say("vm-guest: a monitor was chosen for the pen and kept");
    Ok(())
}

pub fn screenshots(bach: &Path) -> Result<Vec<String>, String> {
    let _ = fs::remove_dir_all(HOME);
    let run = session(bach, RUN, Ending::LogoutMenu, NO_BUS, |child| {
        reach(&ONE_FOR_COMMANDS, child)?;
        listening(child, "before it took Wayland clients")?;
        bachctl(bach, &SCALED)?;
        bachctl(bach, &["keep"])?;
        let first = started(bach, NAME)?;
        let whole = || taken().iter().any(|path| is_whole(path));
        let mut keyboard = Keyboard::heard_by_pressing(&M, AGAIN_AFTER, whole)
            .map_err(|why| format!("{NAME} saved no picture of a whole screen: {why}"))?;
        say("vm-guest: the screenshot tool saved a picture of the screen");
        let before = its_socket();
        let second = RefCell::new(picking_after(bach, before)?);
        let until = Instant::now() + ENDS_WITHIN;
        keyboard
            .press_until(&ESCAPE, AGAIN_AFTER, || {
                let ended = second.borrow_mut().0.try_wait();
                ended
                    .map(|ended| ended.is_some())
                    .map_err(|e| e.to_string())
            })
            .map_err(|why| format!("{NAME} did not end when Escape was pressed: {why}"))?;
        let status = finish(&mut second.borrow_mut().0, until)
            .map_err(|_| format!("{NAME} took too long to end at Escape"))?;
        if !status.success() || taken().len() != 1 {
            return Err(format!("{NAME} did not give up at Escape: {status}"));
        }
        chooses_where_the_pen_draws(bach, &mut keyboard)?;
        drop(first);
        for name in [NAME, TABLET] {
            for ending in ["lock", "sock"] {
                let _ = fs::remove_file(format!("{RUNTIME}/{name}-{SOCKET}.{ending}"));
            }
        }
        Ok(())
    });
    let _ = fs::remove_dir_all(HOME);
    Ok(ended(run, "a logout"))
}

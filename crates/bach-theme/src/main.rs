mod apps;
mod parts;
mod wallpaper;

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bach_theme::{Followed, LOOKS_EVERY, SHADES, Shade, by_hand};

const USAGE: &str = "usage: bach-theme\n       bach-theme dark|light|toggle|file\n       bach-theme check|write|wallpaper\n\nTells other people's apps to be dark or light and which accent to take, as ~/.config/bach/theme.kdl says, until Bach ends. Start it from wm.kdl with `autostart \"bach-theme\"`.\n`dark`, `light` and `toggle` change everything at once, until you save that file, log out or say `file`. `check` says what is wrong with the file. `write` puts the colours for the bar, the notifications, the launcher and the terminal of Bach's desktop into $XDG_RUNTIME_DIR/bach-theme, as `bach-theme` does by itself at each change. `wallpaper` shows the wallpaper of the theme with swaybg and changes it with the theme, until Bach ends.";

fn say(line: &str) {
    let _ = writeln!(io::stderr().lock(), "bach-theme: {line}");
}

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-theme") {
        return ended;
    }
    let words: Vec<_> = env::args_os().skip(1).collect();
    let words: Vec<_> = words.iter().map(|word| word.to_str()).collect();
    let done = match words.as_slice() {
        [] => serves(),
        [Some("check")] => checks().map(drop),
        [Some("write")] => checks().and_then(|followed| parts::write(&followed)),
        [Some("wallpaper")] => hangs(),
        [Some("file")] => chooses(None),
        [Some("toggle")] => {
            let mut followed = followed();
            followed.looks(|_| {});
            chooses(Some(match followed.mode() {
                Shade::Dark => Shade::Light,
                Shade::Light => Shade::Dark,
            }))
        }
        [Some(word)] => match SHADES.into_iter().find(|(name, _)| name == word) {
            Some((_, shade)) => chooses(Some(shade)),
            None => Err(USAGE.to_string()),
        },
        _ => Err(USAGE.to_string()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            say(&why);
            ExitCode::FAILURE
        }
    }
}

fn followed() -> Followed {
    Followed::named(|name| env::var_os(name))
}

fn checks() -> Result<Followed, String> {
    let mut followed = followed();
    let problems = std::cell::Cell::new(0);
    followed.looks(|problem| {
        problems.set(problems.get() + 1);
        say(problem);
    });
    match problems.get() {
        0 => Ok(followed),
        _ => Err("theme.kdl cannot be used as it is".to_string()),
    }
}

fn chosen() -> Result<PathBuf, String> {
    by_hand(|name| env::var_os(name)).ok_or("XDG_RUNTIME_DIR names no folder".to_string())
}

fn chooses(shade: Option<Shade>) -> Result<(), String> {
    let path = chosen()?;
    let named = SHADES
        .into_iter()
        .find(|(_, one)| Some(*one) == shade)
        .map(|(name, _)| name);
    let done = match named {
        Some(name) => {
            let new = path.with_extension("new");
            fs::write(&new, name).and_then(|()| fs::rename(&new, &path))
        }
        None => gone(&path),
    };
    done.map_err(|error| format!("{}: {error}", path.display()))
}

fn gone(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn session() -> Result<UnixStream, String> {
    let display = env::var_os("WAYLAND_DISPLAY").ok_or("there is no Wayland session here")?;
    let folder = env::var_os("XDG_RUNTIME_DIR").unwrap_or_default();
    let path = Path::new(&folder).join(OsStr::new(&display));
    let because = |error| format!("cannot reach the session: {error}");
    let session = UnixStream::connect(path).map_err(because)?;
    session
        .set_read_timeout(Some(LOOKS_EVERY))
        .map_err(because)?;
    Ok(session)
}

fn serves() -> Result<(), String> {
    let session = session()?;
    chooses(None)?;
    let mut begins = true;
    follows(session, |followed, changed| {
        if changed || begins {
            tells(followed);
        }
        begins = false;
    });
    Ok(())
}

fn hangs() -> Result<(), String> {
    let mut wallpaper = wallpaper::Wallpaper::default();
    follows(session()?, |followed, _| {
        wallpaper.shows(followed.wallpaper(), say)
    });
    Ok(())
}

fn follows(mut session: UnixStream, mut each: impl FnMut(&Followed, bool)) {
    let mut followed = followed();
    loop {
        let changed = followed.looks(say);
        each(&followed, changed);
        match session.read(&mut [0; 64]) {
            Ok(0) => return,
            Ok(_) => {}
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

fn tells(followed: &Followed) {
    match parts::write(followed) {
        Ok(()) => parts::tell(),
        Err(why) => say(&why),
    }
    apps::told(followed, say);
}

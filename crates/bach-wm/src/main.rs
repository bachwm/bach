use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bach_signs::icons::Places;
use bach_theme::Followed;
use bach_wm::reload::Source;
use bach_wm::session::{self, Session};
use bach_wm::tell::How;
use bach_wm::usual::{self, Copy, Usual};
use bach_wm::{Beside, config, run, say, say_last, start, talk, watch};

const USAGE: &str = "usage: bach-wm\n       bach-wm check [FILE]\n       bach-wm own-settings\n       bach-wm msg ACTION\n       bach-wm msg [--json] windows|workspaces|monitors|mode|settings|rules\n       bach-wm msg watch [windows] [workspaces] [monitors] [mode]\n\nRun by Bach unless config.kdl's `window-manager` line says otherwise, or by hand with `bachctl wm take bach-wm`. `check` reads FILE, or ~/.config/bach/wm.kdl, or else the default settings, and says what is wrong with them. `own-settings` copies the default settings to ~/.config/bach/wm.kdl, for you to change, and never touches a file that is there. `msg` has the running bach-wm do what a key can do, in the words of a `bind` line, as in `bach-wm msg workspace 3` or `bach-wm msg run firefox`; with one of the other words it says what bach-wm knows, with `--json` for a program. `watch` writes one line of JSON now and another whenever one of the named things changes.";

fn tell(line: &str) {
    let _ = writeln!(std::io::stdout().lock(), "{line}");
}

fn check_default(own: &str, usual: &Usual, terminal: Vec<String>) -> ExitCode {
    match config::of_the_default(usual, terminal) {
        Ok(_) => {
            tell(&format!(
                "{own}bach-wm goes by the default settings of {}: fine",
                usual.file.display()
            ));
            ExitCode::SUCCESS
        }
        Err(problems) => {
            for problem in problems {
                tell(&problem);
            }
            ExitCode::FAILURE
        }
    }
}

fn check(
    file: Option<PathBuf>,
    named: bool,
    usual: impl FnOnce() -> Result<Option<Usual>, String>,
    terminal: Vec<String>,
) -> ExitCode {
    let examined = match &file {
        Some(file) => config::examine(file, &bach_file::read(file), terminal.clone()),
        None => Ok(None),
    };
    if !named && matches!(examined, Ok(None)) {
        let own = file
            .as_ref()
            .map(|file| format!("{} does not exist; ", file.display()))
            .unwrap_or_default();
        match usual() {
            Ok(Some(usual)) => return check_default(&own, &usual, terminal),
            Ok(None) => {}
            Err(why) => {
                tell(&why);
                return ExitCode::FAILURE;
            }
        }
    }
    let Some(file) = file else {
        tell("no file to check: neither XDG_CONFIG_HOME nor HOME is set to a full path");
        return ExitCode::FAILURE;
    };
    match examined {
        Ok(Some(_)) => {
            tell(&format!("{}: fine", file.display()));
            ExitCode::SUCCESS
        }
        Ok(None) if named => {
            tell(&format!("{}: no such file", file.display()));
            ExitCode::FAILURE
        }
        Ok(None) => {
            tell(&format!(
                "{} does not exist; bach-wm starts with its built-in settings, and one that runs keeps those it has",
                file.display()
            ));
            ExitCode::SUCCESS
        }
        Err(problems) => {
            for problem in problems {
                tell(&problem);
            }
            ExitCode::FAILURE
        }
    }
}

type Named = fn(Option<OsString>, Option<OsString>) -> Result<PathBuf, String>;

fn socket(named: Named) -> Result<PathBuf, String> {
    named(
        std::env::var_os("XDG_RUNTIME_DIR"),
        std::env::var_os("WAYLAND_DISPLAY"),
    )
}

fn msg(words: Vec<String>) -> ExitCode {
    let answer = socket(talk::path).and_then(|path| {
        if watch::asks_to_watch(&words) {
            let out = std::io::stdout().lock();
            return watch::watch(talk::CLIENT_WAITS, path, words, out).map(|()| String::new());
        }
        talk::ask_within(talk::CLIENT_WAITS, path, words)?
    });
    let said = answer.and_then(|text| {
        let mut out = std::io::stdout().lock();
        let written = out.write_all(text.as_bytes()).and_then(|()| out.flush());
        written.or_else(watch::unless_the_reader_went)
    });
    match said {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            say_last(&why);
            ExitCode::FAILURE
        }
    }
}

fn own_settings(path: Option<&Path>, usual: Result<Option<Usual>, String>) -> ExitCode {
    let done = usual.and_then(|usual| usual::become_own(path, usual.as_ref()));
    tell(done.as_ref().unwrap_or_else(|why| why));
    if done.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-wm") {
        return ended;
    }
    let _ = rustix::thread::set_name(c"bach-wm");
    let mut words = std::env::args_os().skip(1);
    let first = words.next();
    if first.as_ref().is_some_and(|word| word == "msg") {
        let words: Result<Vec<String>, _> = words.map(|word| word.into_string()).collect();
        return match words {
            Ok(words) if !words.is_empty() => msg(words),
            Ok(_) => {
                say_last(USAGE);
                ExitCode::from(2)
            }
            Err(word) => {
                say_last(&format!("not UTF-8 text: {}", word.display()));
                ExitCode::from(2)
            }
        };
    }
    if first.as_ref().is_some_and(|word| word == session::LASTS) {
        let (Some(path), None) = (words.next().map(PathBuf::from), words.next()) else {
            say_last(USAGE);
            return ExitCode::from(2);
        };
        return match session::lasts_with(&path) {
            Ok(()) => ExitCode::SUCCESS,
            Err(why) => {
                say_last(&why);
                ExitCode::FAILURE
            }
        };
    }
    let terminal = start::terminal(std::env::var_os("TERMINAL"), std::env::var_os("PATH"));
    let path = config::path(|name| std::env::var_os(name));
    let folders = usual::folders(std::env::var_os("XDG_CONFIG_DIRS"));
    let copy = Copy::of_this_bach(
        std::env::var_os("XDG_RUNTIME_DIR"),
        std::env::var_os("WAYLAND_DISPLAY"),
    );
    let that_counts = || usual::that_counts(copy.as_ref(), &folders);
    match first {
        None => {}
        Some(word) if word == "own-settings" && words.next().is_none() => {
            return own_settings(path.as_deref(), that_counts());
        }
        Some(word) if word == "check" => {
            let named = words.next().map(PathBuf::from);
            if words.next().is_some() {
                say_last(USAGE);
                return ExitCode::from(2);
            }
            let is_named = named.is_some();
            return check(named.or(path), is_named, that_counts, terminal);
        }
        Some(_) => {
            say_last(USAGE);
            return ExitCode::from(2);
        }
    }
    let (usual, notes) = usual::for_the_session(copy.as_ref(), &folders);
    for note in notes {
        say(&note);
    }
    let (settings, standing, source) = Source::begin(path, usual, terminal);
    if let How::Refused { problems, .. } | How::UsualRefused { problems } = &standing.how {
        for problem in problems {
            say(problem);
        }
        say(&match &standing.usual {
            Some(usual) => format!(
                "starting with the default settings of {} instead",
                usual.display()
            ),
            None => "starting with the built-in settings instead".to_string(),
        });
    }
    let named = |name: &str| std::env::var_os(name);
    let state = bach_file::folder(named, "XDG_STATE_HOME", ".local/state");
    let socket = socket(talk::own_path)
        .map_err(|why| say(&format!("`bach-wm msg` will not work: {why}")))
        .ok();
    let mut theme = Followed::named(|name| std::env::var_os(name));
    theme.looks(say);
    let beside = Beside {
        state,
        source,
        socket,
        session: Some(Session::of(
            |name| std::env::var_os(name),
            session::Own::program(),
        )),
        standing,
        icons: Places::of_this_session(),
        theme: Some(theme),
    };
    match run(settings, beside) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            say_last(&error);
            ExitCode::FAILURE
        }
    }
}

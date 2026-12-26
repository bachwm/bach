use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use bach_config::autoname;
use bach_file::Followed;
use bach_wm::autoname::names;
use bach_wm::{naming, talk};

const USAGE: &str = "usage: bach-wm-autoname\n       bach-wm-autoname check [FILE]\n\nNames the workspaces of the running bach-wm after the apps on them, as ~/.config/bach/autoname.kdl says, until bach-wm ends. Start it from wm.kdl with `autostart-always \"bach-wm-autoname\"`. `check` reads FILE, or that file, and says what is wrong with it.";

fn say(line: &str) {
    let _ = writeln!(std::io::stderr().lock(), "bach-wm-autoname: {line}");
}

fn tell(line: &str) {
    let _ = writeln!(std::io::stdout().lock(), "{line}");
}

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-wm-autoname") {
        return ended;
    }
    let mut words = std::env::args_os().skip(1);
    let config = bach_file::of_settings(|name| std::env::var_os(name));
    let path = config.map(|config| config.join("bach/autoname.kdl"));
    match (words.next(), words.next(), words.next()) {
        (None, ..) => {}
        (Some(word), file, None) if word == "check" => {
            let path = file.map(PathBuf::from).or(path);
            return match bach_file::checked(path.as_deref(), autoname::read) {
                Ok(fine) => {
                    tell(&fine);
                    ExitCode::SUCCESS
                }
                Err(problems) => {
                    problems.iter().for_each(|problem| tell(problem));
                    ExitCode::FAILURE
                }
            };
        }
        _ => {
            say(USAGE);
            return ExitCode::from(2);
        }
    }
    let mut file = Followed::new(path, autoname::read);
    let named = talk::path(
        std::env::var_os("XDG_RUNTIME_DIR"),
        std::env::var_os("WAYLAND_DISPLAY"),
    )
    .and_then(|socket| {
        naming::name_all(
            &socket,
            || say("naming the workspaces"),
            |rooms| names(file.settings(say), &rooms),
        )
    });
    match named {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            say(&why);
            ExitCode::FAILURE
        }
    }
}

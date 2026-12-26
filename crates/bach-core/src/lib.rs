#![cfg_attr(not(test), deny(clippy::print_stdout, clippy::print_stderr))]

mod adapter;
mod backend;
mod blackbox;
mod control;
mod counter;
mod escape;
mod flip;
mod kept;
mod listener;
mod padlock;
mod remembered;
mod resting;
mod says;
mod settings;
mod smooth;
pub mod starter;
mod strain;
mod watchdog;
mod wayland;

pub use watchdog::Pulse;
pub use wayland::{Canvas, Host, Monitor, Offer, Server, watch};

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use adapter::driver::{scale_as_written, turn_as_written};
use adapter::{Look, PLACES_TOLD};
use bach_config::{Command, LockContract};
use bach_model::{LoginEnd, PlaceId, Scale, Shows, Spot};
use backend::gpu::Wish;
use backend::tty::{Asked, Reason, Report, Serves};
use remembered::Keeper;
use rustix::process::{Signal, getpid, kill_process};

const LONGEST_LIMIT_SECONDS: u64 = 24 * 60 * 60;
const LOGIN_GIVEN_UP: u8 = 10;
const SAID_WITHIN: Duration = Duration::from_secs(1);
const USAGE: &str =
    "usage: bach [--tty [--for SECONDS] [--safe-mode] [--draw auto|cpu|gpu] | --login | --version]";
const STAGE_USAGE: &str = "usage: lock-stage [--plain] [PROGRAM ARGS]";
const KEY_LOG: &str = "WAYLAND_DEBUG";
const NO_KEY_LOG: &str = "WAYLAND_DEBUG would write each key into the log, those of your password too: Bach goes on without it";
const LOGIN_STAGE_USAGE: &str = "usage: login-stage [PROGRAM ARGS]";
const FAULT_STOPS: &str =
    "found a fault in what it keeps of the screens and stopped, as a build for development does";

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Nested,
    Tty {
        limit: Option<Duration>,
        safe_mode: bool,
        draw: Wish,
    },
    Login,
    Help,
}

fn text_args(args: impl IntoIterator<Item = OsString>, usage: &str) -> Result<Vec<String>, String> {
    args.into_iter()
        .map(|arg| {
            arg.into_string()
                .map_err(|arg| format!("unreadable argument {arg:?}\n{usage}"))
        })
        .collect()
}

fn parse(args: &[String]) -> Result<Mode, String> {
    match args {
        [] => return Ok(Mode::Nested),
        [flag] if flag == "--help" || flag == "-h" => return Ok(Mode::Help),
        [flag] if flag == "--login" => return Ok(Mode::Login),
        _ => {}
    }
    let Some((first, mut rest)) = args.split_first() else {
        return Err(USAGE.to_string());
    };
    if first != "--tty" {
        return Err(USAGE.to_string());
    }
    let mut limit = None;
    let mut safe_mode = false;
    let mut draw = None;
    loop {
        rest = match rest {
            [] => break,
            [flag, seconds, rest @ ..] if flag == "--for" && limit.is_none() => {
                match seconds.parse::<u64>() {
                    Ok(value) if (1..=LONGEST_LIMIT_SECONDS).contains(&value) => {
                        limit = Some(Duration::from_secs(value));
                    }
                    _ => {
                        return Err(format!(
                            "--for takes whole seconds from 1 to {LONGEST_LIMIT_SECONDS}\n{USAGE}"
                        ));
                    }
                }
                rest
            }
            [flag, rest @ ..] if flag == "--safe-mode" && !safe_mode => {
                safe_mode = true;
                rest
            }
            [flag, word, rest @ ..] if flag == "--draw" && draw.is_none() => {
                draw = Some(
                    Wish::written(word)
                        .ok_or_else(|| format!("--draw takes auto, cpu or gpu\n{USAGE}"))?,
                );
                rest
            }
            _ => return Err(USAGE.to_string()),
        };
    }
    Ok(Mode::Tty {
        limit,
        safe_mode,
        draw: draw.unwrap_or_default(),
    })
}

fn as_a_part(flag: &str, serves: impl FnOnce() -> Result<(), String>) -> Option<ExitCode> {
    let first = std::env::args_os().nth(1);
    first.filter(|first| first == flag).map(|_| match serves() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => ended_with(Err(error)),
    })
}

pub fn run() -> ExitCode {
    let part = as_a_part(starter::FLAG, starter::serve);
    if let Some(ended) = part.or_else(|| as_a_part(listener::FLAG, listener::serve)) {
        return ended;
    }
    let outcome =
        match text_args(std::env::args_os().skip(1), USAGE).and_then(|args| parse(&args)) {
            Ok(Mode::Help) => {
                says::result(USAGE);
                return ExitCode::SUCCESS;
            }
            Ok(Mode::Nested) => backend::nested::run()
                .map(|frames| format!("stopped cleanly after {frames} frames")),
            Ok(Mode::Tty {
                limit,
                safe_mode,
                draw,
            }) => tty(limit, safe_mode, draw),
            Ok(Mode::Login) => return login(),
            Err(error) => Err(error),
        };
    ended_with(outcome)
}

fn ended_with(outcome: Result<String, String>) -> ExitCode {
    let code = match outcome {
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    };
    ended_as(outcome, code)
}

fn ended_as(outcome: Result<String, String>, code: ExitCode) -> ExitCode {
    says::start();
    match outcome {
        Ok(message) => says::result(&format!("bach: {message}")),
        Err(error) => says::line(&error),
    }
    says::finish(SAID_WITHIN);
    code
}

pub fn lock_stage(guard: &str, own_program: &str) -> ExitCode {
    let names = starter::Beside {
        guard,
        lock: own_program,
        ..starter::BESIDE
    };
    if let Some(ended) = as_a_part(starter::FLAG, || starter::serve_with(&names)) {
        return ended;
    }
    let played = text_args(std::env::args_os().skip(1), STAGE_USAGE)
        .and_then(|words| staged(&words))
        .and_then(|(program, contract)| stage(program, contract));
    ended_with(played.map(|frames| format!("the stage ended after {frames} frames")))
}

pub fn login_stage(guard: &str, own_program: &str) -> ExitCode {
    let names = starter::Beside {
        guard,
        login: own_program,
        ..starter::BESIDE
    };
    if let Some(ended) = as_a_part(starter::FLAG, || starter::serve_with(&names)) {
        return ended;
    }
    let played = text_args(std::env::args_os().skip(1), LOGIN_STAGE_USAGE)
        .and_then(|words| named(&words, LOGIN_STAGE_USAGE))
        .and_then(|program| stage_of_a_login(program, guard));
    ended_with(played.map(|frames| format!("the stage ended after {frames} frames")))
}

fn staged(words: &[String]) -> Result<(Option<Command>, LockContract), String> {
    let (words, contract) = match words {
        [flag, words @ ..] if flag == "--plain" => (words, LockContract::Plain),
        _ => (words, LockContract::Guarded),
    };
    match named(words, STAGE_USAGE)? {
        None if contract == LockContract::Plain => Err(STAGE_USAGE.to_string()),
        program => Ok((program, contract)),
    }
}

fn named(words: &[String], usage: &str) -> Result<Option<Command>, String> {
    match words {
        [] => Ok(None),
        [program, ..] if program.is_empty() || program.starts_with('-') => Err(usage.to_string()),
        [program, args @ ..] => Ok(Some(Command {
            program: program.clone(),
            args: args.to_vec(),
        })),
    }
}

fn stage(program: Option<Command>, contract: LockContract) -> Result<u64, String> {
    let (folder, own) = (stage_folder()?, starter::this_program()?);
    let starter = starter::Starter::launch_apart(&own, folder.path())?;
    let stop = backend::stage::stop_signals()?;
    says::start();
    let paths = settings::paths(|name| std::env::var_os(name));
    let read = settings::only_read(paths, settings::PATIENCE);
    let keyboard = read.settings.keyboard;
    backend::stage::locks(starter, program, contract, keyboard.as_ref(), stop)
}

fn stage_of_a_login(program: Option<Command>, guard: &str) -> Result<u64, String> {
    let (folder, own) = (stage_folder()?, starter::this_program()?);
    let starter = starter::Starter::launch_apart_for_a_login(&own, folder.path())?;
    let stop = backend::stage::stop_signals()?;
    says::start();
    let mut login = settings_of_a_login().login;
    login.program = program.or(login.program);
    backend::stage::logs_in(starter, login, &own.with_file_name(guard), stop)
}

fn settings_of_a_login() -> settings::login::Loaded {
    let file = Path::new(settings::login::FILE);
    let read = settings::login::start(file, settings::login::OWNER, settings::PATIENCE);
    for note in &read.notes {
        says::line(note);
    }
    read
}

fn stage_folder() -> Result<backend::stage::Folder, String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR");
    let runtime = runtime.map_or_else(std::env::temp_dir, PathBuf::from);
    backend::stage::Folder::within(&runtime)
}

fn goes_on_without_a_key_log() -> Result<(), String> {
    if std::env::var_os(KEY_LOG).is_none() {
        return Ok(());
    }
    says::start();
    says::line(NO_KEY_LOG);
    says::finish(SAID_WITHIN);
    let mut args = std::env::args_os();
    let name = args.next().unwrap_or_default();
    #[expect(
        clippy::disallowed_methods,
        reason = "Bach has opened nothing yet, and no second program comes of it (ADR 0457)"
    )]
    let mut again = std::process::Command::new(starter::this_program()?);
    let error = again.arg0(name).args(args).env_remove(KEY_LOG).exec();
    Err(format!("cannot start again without {KEY_LOG}: {error}"))
}

fn slept_at_the_login(told: Option<&str>) -> Option<Duration> {
    told?.parse().ok().map(Duration::from_millis)
}

fn tty(limit: Option<Duration>, safe_mode: bool, draw: Wish) -> Result<String, String> {
    goes_on_without_a_key_log()?;
    let starter = starter::Starter::launch();
    let paths = settings::paths(|name| std::env::var_os(name));
    let later = settings::Later::default();
    let stop = backend::tty::stop_signals()?;
    says::start();
    let starter = starter
        .map_err(|error| {
            says::line(&format!(
                "{error}; no window manager or emergency terminal can be started"
            ));
        })
        .ok();
    let loaded = settings::start(
        paths.clone(),
        safe_mode,
        settings::PATIENCE,
        later.clone(),
        |note| says::line(&note),
    );
    for note in &loaded.notes {
        says::line(note);
    }
    let login = backend::tty::SinceTheLogin {
        slept: slept_at_the_login(std::env::var(starter::SLEPT).ok().as_deref()),
        knows_whether_to_lock: loaded.knows_whether_to_lock(),
    };
    let told = loaded.told(safe_mode);
    let standing = control::Standing {
        source: loaded.source,
        safe_mode,
        trouble: loaded.trouble,
    };
    let (layouts, keeper) = memory(loaded.layouts, || keeper(&paths));
    let (changes, kept) = memory(loaded.changes, || changes_keeper(&paths));
    let reload = watched(&paths, safe_mode, loaded.seen, later);
    let asked = Asked {
        limit,
        draw: if safe_mode { Wish::Cpu } else { draw },
        starter,
        pulse: Pulse::default(),
        serves: Serves::Session {
            x11: wayland::x11::installed(settings::PATIENCE),
            login,
        },
    };
    backend::tty::run(
        asked,
        &loaded.settings,
        layouts,
        backend::tty::Disk {
            layouts: keeper,
            kept,
            changes,
            reload,
        },
        stop,
        &told,
        standing,
    )
    .and_then(|report| ended(&report))
}

fn login() -> ExitCode {
    let played = greets();
    let code = login_ended(played.as_ref().ok().map(|report| report.reason));
    let outcome = played.and_then(|report| ended(&report));
    ended_as(outcome, ExitCode::from(code))
}

fn login_ended(reason: Option<Reason>) -> u8 {
    match reason {
        Some(Reason::Login(LoginEnd::SessionStarts)) => 0,
        Some(Reason::Login(LoginEnd::GaveUp)) => LOGIN_GIVEN_UP,
        _ => 1,
    }
}

fn hangs(doing: watchdog::Doing) {
    let seconds = watchdog::HANGS_AFTER.as_secs();
    let how = doing.told();
    let says = format!("the login has stood still for {seconds} seconds {how} and ends");
    says::at_last(&says, SAID_WITHIN);
    let _ = kill_process(getpid(), Signal::KILL);
}

fn greets() -> Result<Report, String> {
    goes_on_without_a_key_log()?;
    let bach = starter::this_program()?;
    let pulse = Pulse::default();
    let ends = watchdog::ends_a_hang(pulse.clone(), hangs)?;
    let starter = starter::Starter::launch_for_a_login(&bach)?;
    ends.keeps(backend::tty::stop_signals)?;
    let guard = bach.with_file_name(starter::GUARD);
    let stop = backend::tty::stop_signals()?;
    says::start();
    let read = settings_of_a_login();
    let settings = read.login.settings.clone();
    let told = settings::login::told(&settings, read.notes.len());
    let asked = Asked {
        limit: None,
        draw: Wish::default(),
        starter: Some(starter),
        pulse,
        serves: Serves::Login {
            login: Box::new(read.login),
            guard,
        },
    };
    let standing = control::Standing {
        source: settings::Source::File,
        safe_mode: false,
        trouble: None,
    };
    let disk = backend::tty::Disk::default();
    backend::tty::run(asked, &settings, Vec::new(), disk, stop, &told, standing)
}

fn ended(report: &Report) -> Result<String, String> {
    match &report.fault {
        Some(fault) => Err(format!("{FAULT_STOPS}: {fault}")),
        None => Ok(describe(report)),
    }
}

fn watched(
    paths: &settings::Paths,
    safe_mode: bool,
    seen: Option<bach_file::Read>,
    later: settings::Later,
) -> Option<backend::tty::Reload> {
    if safe_mode {
        return None;
    }
    let file = paths.file.clone()?;
    let (tell, news) = calloop::channel::sync_channel::<settings::watch::Taken>(1);
    let tells = move |taken| tell.send(taken).is_ok();
    let asking = settings::watch::start(file, seen, says::line, tells).map_err(|error| {
        says::line(&format!(
            "cannot start the thread that watches the settings file ({error}); a change to the file is not noticed in this run"
        ));
        control::not_watching(&error)
    });
    let copies = settings::Copies::start(paths, later, |note| says::line(&note))
        .map_err(|error| says::line(&error))
        .ok();
    Some(backend::tty::Reload {
        news,
        copies,
        asking,
    })
}

fn memory<T: Default>(
    read: Option<T>,
    start: impl FnOnce() -> Option<Keeper>,
) -> (T, Option<Keeper>) {
    match read {
        Some(read) => (read, start()),
        None => (T::default(), None),
    }
}

fn keeper(paths: &settings::Paths) -> Option<Keeper> {
    let (path, new, lock) = (
        paths.layouts.clone()?,
        paths.layouts_new.clone()?,
        paths.layouts_lock.clone()?,
    );
    match Keeper::start(path, new, lock) {
        Ok(keeper) => Some(keeper),
        Err(problem) => {
            says::line(&problem);
            None
        }
    }
}

fn changes_keeper(paths: &settings::Paths) -> Option<Keeper> {
    let (path, new, lock) = (
        paths.changes.clone()?,
        paths.changes_new.clone()?,
        paths.changes_lock.clone()?,
    );
    kept::keeper(path, new, lock)
        .map_err(|problem| says::line(&problem))
        .ok()
}

fn desktop(spots: &[Spot], looks: &[(PlaceId, Look)]) -> String {
    if spots.is_empty() {
        return "empty".to_string();
    }
    let mut spots = spots.to_vec();
    spots.sort_by_key(|spot| (spot.at, spot.place));
    let told: Vec<String> = spots
        .iter()
        .take(PLACES_TOLD)
        .map(|spot| {
            let mut told = format!(
                "{} at {},{} {}x{}",
                spot.place.0, spot.at.x, spot.at.y, spot.size.width, spot.size.height
            );
            let look = looks.iter().find(|(place, _)| *place == spot.place);
            if let Some((_, look)) = look {
                if look.scale != Scale::ONE {
                    told.push_str(" scale ");
                    told.push_str(&scale_as_written(*look));
                }
                if let Some(turn) = turn_as_written(look.turn) {
                    told.push_str(" turned ");
                    told.push_str(turn);
                }
                if look.flipped {
                    told.push_str(" flipped");
                }
            }
            told
        })
        .collect();
    let mut mirrors: Vec<(PlaceId, PlaceId, Look)> = looks
        .iter()
        .filter_map(|(place, look)| match look.shows {
            Shows::Copy(copied) => Some((*place, copied, *look)),
            Shows::Own => None,
        })
        .filter(|(_, copied, _)| spots.iter().any(|spot| spot.place == *copied))
        .collect();
    mirrors.sort_by_key(|(place, _, _)| *place);
    let mirrors = mirrors.iter().map(|(place, copied, look)| {
        let turn = turn_as_written(look.turn)
            .map(|turn| format!(" turned {turn}"))
            .unwrap_or_default();
        let flip = if look.flipped { " flipped" } else { "" };
        format!("{} mirrors {}{turn}{flip}", place.0, copied.0)
    });
    let told: Vec<String> = told.into_iter().chain(mirrors).take(PLACES_TOLD).collect();
    told.join(", ")
}

fn describe(report: &Report) -> String {
    let reason = match report.reason {
        Reason::Keys => "Ctrl+Alt+Backspace",
        Reason::Logout => "a logout",
        Reason::Signal => "a stop signal",
        Reason::TimeLimit => "the time limit",
        Reason::Fault => "a fault of its own",
        Reason::Login(LoginEnd::SessionStarts) => "the start of a session",
        Reason::Login(LoginEnd::GaveUp) => "giving the login screen up",
        Reason::Login(LoginEnd::Failed) => "a failure of the login",
    };
    let frames: Vec<String> = report.frames.iter().map(u64::to_string).collect();
    let mut places: Vec<String> = report.places.iter().map(u64::to_string).collect();
    if places.is_empty() {
        places.push("none".to_string());
    }
    if report.more_places > 0 {
        places.push(format!("and {} more", report.more_places));
    }
    format!(
        "stopped cleanly by {reason}; screens lit since the start: {}; frames per screen now: {}; stalled screens: {}; display errors: {}; desktop: {}; places given: {}",
        report.lit,
        frames.join(", "),
        report.stalled,
        report.errors,
        desktop(&report.desktop, &report.looks),
        places.join(" ")
    )
}

#[cfg(test)]
mod tests {
    use bach_model::Arrangement;

    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_string()).collect()
    }

    #[test]
    fn what_the_guard_noted_at_the_login_is_a_number_or_nothing() {
        let ms = Duration::from_millis;
        assert_eq!(slept_at_the_login(Some("61000")), Some(ms(61_000)));
        for nothing in [None, Some(""), Some("61 s"), Some("-1")] {
            assert_eq!(slept_at_the_login(nothing), None);
        }
    }

    #[test]
    fn only_a_session_that_starts_ends_the_login_well_and_giving_up_has_a_code_of_its_own() {
        let ends = |end| login_ended(Some(Reason::Login(end)));
        assert_eq!(ends(LoginEnd::SessionStarts), 0);
        assert_eq!(ends(LoginEnd::GaveUp), 10);
        assert_eq!(ends(LoginEnd::Failed), 1);
        for other in [
            Reason::Keys,
            Reason::Logout,
            Reason::Signal,
            Reason::TimeLimit,
            Reason::Fault,
        ] {
            assert_eq!(login_ended(Some(other)), 1);
        }
        assert_eq!(login_ended(None), 1);
    }

    #[test]
    fn a_memory_that_was_not_read_is_not_written_in_this_run() {
        let mut asked = false;
        let (layouts, keeper) = memory::<Vec<Arrangement>>(None, || {
            asked = true;
            Keeper::start_with(|_| Ok(())).ok()
        });
        assert!(layouts.is_empty());
        assert!(keeper.is_none());
        assert!(!asked);

        let (layouts, keeper) =
            memory::<Vec<Arrangement>>(Some(Vec::new()), || Keeper::start_with(|_| Ok(())).ok());
        assert!(layouts.is_empty());
        assert!(keeper.is_some_and(|keeper| keeper.finish(Duration::from_secs(5))));
    }

    #[test]
    fn no_arguments_opens_the_nested_window() {
        assert_eq!(parse(&args(&[])), Ok(Mode::Nested));
        assert_eq!(parse(&args(&["--login"])), Ok(Mode::Login));
        assert!(parse(&args(&["--login", "--tty"])).is_err());
        assert!(parse(&args(&["--tty", "--login"])).is_err());
    }

    #[test]
    fn tty_mode_runs_until_it_is_ended_unless_a_time_limit_is_given() {
        assert_eq!(
            parse(&args(&["--tty"])),
            Ok(Mode::Tty {
                limit: None,
                safe_mode: false,
                draw: Wish::Auto,
            })
        );
        assert_eq!(
            parse(&args(&["--tty", "--for", "300"])),
            Ok(Mode::Tty {
                limit: Some(Duration::from_secs(300)),
                safe_mode: false,
                draw: Wish::Auto,
            })
        );
    }

    #[test]
    fn safe_mode_is_asked_for_with_a_flag_before_or_after_the_time_limit() {
        let safe = |limit: Option<u64>| {
            Ok(Mode::Tty {
                limit: limit.map(Duration::from_secs),
                safe_mode: true,
                draw: Wish::Auto,
            })
        };
        assert_eq!(parse(&args(&["--tty", "--safe-mode"])), safe(None));
        assert_eq!(
            parse(&args(&["--tty", "--for", "9", "--safe-mode"])),
            safe(Some(9))
        );
        assert_eq!(
            parse(&args(&["--tty", "--safe-mode", "--for", "9"])),
            safe(Some(9))
        );
        assert!(parse(&args(&["--safe-mode"])).is_err());
        assert!(parse(&args(&["--tty", "--safe-mode", "--safe-mode"])).is_err());
        assert!(parse(&args(&["--tty", "--for", "9", "--for", "9"])).is_err());
        assert!(parse(&args(&["--tty", "--for"])).is_err());
        assert!(parse(&args(&["--safe-mode", "--tty"])).is_err());
    }

    #[test]
    fn how_bach_draws_is_asked_for_with_one_of_three_words() {
        let drawn = |draw| {
            Ok(Mode::Tty {
                limit: None,
                safe_mode: false,
                draw,
            })
        };
        assert_eq!(parse(&args(&["--tty"])), drawn(Wish::Auto));
        assert_eq!(
            parse(&args(&["--tty", "--draw", "auto"])),
            drawn(Wish::Auto)
        );
        assert_eq!(parse(&args(&["--tty", "--draw", "cpu"])), drawn(Wish::Cpu));
        assert_eq!(parse(&args(&["--tty", "--draw", "gpu"])), drawn(Wish::Gpu));
        assert!(parse(&args(&["--tty", "--draw"])).is_err());
        assert!(parse(&args(&["--tty", "--draw", "fast"])).is_err());
        assert!(parse(&args(&["--tty", "--draw", "cpu", "--draw", "gpu"])).is_err());
        assert!(parse(&args(&["--draw", "gpu"])).is_err());
    }

    #[test]
    fn the_time_limit_is_bounded() {
        assert!(parse(&args(&["--tty", "--for", "0"])).is_err());
        assert_eq!(
            parse(&args(&["--tty", "--for", "86400"])),
            Ok(Mode::Tty {
                limit: Some(Duration::from_secs(24 * 60 * 60)),
                safe_mode: false,
                draw: Wish::Auto,
            })
        );
        assert_eq!(
            parse(&args(&["--tty", "--for", "86401"])),
            Err(format!(
                "--for takes whole seconds from 1 to 86400\n{USAGE}"
            ))
        );
        assert!(parse(&args(&["--tty", "--for", "soon"])).is_err());
    }

    #[test]
    fn the_stage_plays_with_its_own_lock_program_or_with_the_one_that_is_named() {
        let staged = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(ToString::to_string).collect();
            staged(&words)
        };
        let lock = |program: &str, args: &[&str]| {
            let args = args.iter().map(ToString::to_string).collect();
            let program = program.to_string();
            Some(Command { program, args })
        };
        let (guarded, plain) = (LockContract::Guarded, LockContract::Plain);
        assert_eq!(staged(&[]), Ok((None, guarded)));
        assert_eq!(
            staged(&["mine", "--plain", "a b"]),
            Ok((lock("mine", &["--plain", "a b"]), guarded))
        );
        assert_eq!(
            staged(&["--plain", "swaylock", "-f"]),
            Ok((lock("swaylock", &["-f"]), plain))
        );
        for wrong in [
            &["--plain"][..],
            &["--plain", ""],
            &[""],
            &["--help"],
            &["-p", "x"],
        ] {
            assert_eq!(staged(wrong), Err(STAGE_USAGE.to_string()), "{wrong:?}");
        }
    }

    #[test]
    fn the_stage_of_a_login_takes_a_program_and_its_arguments_and_no_flag() {
        let named = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(ToString::to_string).collect();
            named(&words, LOGIN_STAGE_USAGE)
        };
        assert_eq!(named(&[]), Ok(None));
        let mine = named(&["mine", "--quick"]).unwrap().unwrap();
        assert_eq!(
            (mine.program.as_str(), &mine.args[..]),
            ("mine", &["--quick".to_string()][..])
        );
        for wrong in ["", "--plain"] {
            assert_eq!(named(&[wrong, "x"]), Err(LOGIN_STAGE_USAGE.to_string()));
        }
    }

    #[test]
    fn arguments_that_are_not_text_are_refused() {
        use std::os::unix::ffi::OsStringExt;
        let bad = OsString::from_vec(vec![b'-', b'-', 0xff]);
        assert!(text_args([OsString::from("--tty"), bad], USAGE).is_err());
        assert_eq!(
            text_args([OsString::from("--tty")], USAGE),
            Ok(vec!["--tty".to_string()])
        );
    }

    fn report(places: Vec<u64>, more_places: u64) -> Report {
        Report {
            reason: Reason::Signal,
            frames: vec![90],
            lit: 3,
            stalled: 0,
            errors: 0,
            places,
            more_places,
            desktop: Vec::new(),
            looks: Vec::new(),
            fault: None,
        }
    }

    #[test]
    fn a_run_that_a_fault_ended_is_a_failure_that_says_what_was_found() {
        assert!(ended(&report(vec![1], 0)).is_ok_and(|text| text.starts_with("stopped cleanly")));
        let faulty = Report {
            reason: Reason::Fault,
            fault: Some("InstanceId(3) and InstanceId(4) both hold CrtcId(40)".to_string()),
            ..report(vec![1], 0)
        };
        assert_eq!(
            ended(&faulty),
            Err(format!(
                "{FAULT_STOPS}: InstanceId(3) and InstanceId(4) both hold CrtcId(40)"
            ))
        );
    }

    #[test]
    fn the_last_line_ends_with_the_places_that_were_given() {
        assert!(
            describe(&report(vec![1, 1, 2], 0))
                .ends_with("display errors: 0; desktop: empty; places given: 1 1 2")
        );
        assert!(describe(&report(Vec::new(), 0)).ends_with("places given: none"));
        assert!(describe(&report(vec![1, 2], 5)).ends_with("places given: 1 2 and 5 more"));
    }

    #[test]
    fn the_last_line_tells_where_each_place_sits_from_the_left() {
        let spot = |place, x, y, width, height| Spot {
            place: bach_model::PlaceId(place),
            at: bach_model::Point { x, y },
            size: bach_model::Size { width, height },
        };
        let mut told = report(vec![1, 2], 0);
        told.desktop = vec![spot(1, 1280, 0, 1920, 1080), spot(2, 0, 0, 1280, 720)];
        assert!(describe(&told).ends_with(
            "display errors: 0; desktop: 2 at 0,0 1280x720, 1 at 1280,0 1920x1080; places given: 1 2"
        ));
        let look = |scale, turn, guessed| Look {
            scale: Scale::new(scale).unwrap(),
            turn,
            flipped: false,
            guessed,
            shows: bach_model::Shows::Own,
        };
        told.desktop = vec![spot(1, 683, 0, 768, 1024), spot(2, 0, 0, 683, 512)];
        told.looks = vec![
            (
                bach_model::PlaceId(1),
                look(120, bach_model::Turn::Right, true),
            ),
            (
                bach_model::PlaceId(2),
                look(180, bach_model::Turn::Upright, false),
            ),
        ];
        assert!(describe(&told).ends_with(
            "desktop: 2 at 0,0 683x512 scale 1.5, 1 at 683,0 768x1024 turned right; places given: 1 2"
        ));
        told.looks = vec![(
            bach_model::PlaceId(2),
            look(150, bach_model::Turn::UpsideDown, true),
        )];
        assert!(describe(&told).contains(
            "desktop: 2 at 0,0 683x512 scale 1.25 turned upside-down, 1 at 683,0 768x1024;"
        ));
        told.looks = vec![(
            bach_model::PlaceId(2),
            Look {
                flipped: true,
                ..look(120, bach_model::Turn::Left, false)
            },
        )];
        assert!(
            describe(&told)
                .contains("desktop: 2 at 0,0 683x512 turned left flipped, 1 at 683,0 768x1024;")
        );
        told.looks = Vec::new();
        told.desktop = (0..40).map(|n| spot(n, 0, 0, 1, 1)).collect();
        assert_eq!(describe(&told).matches(" at 0,0 1x1").count(), PLACES_TOLD);
    }

    #[test]
    fn the_last_line_names_each_mirror_after_the_spots_with_the_place_it_copies() {
        let spot = |place, x, width, height| Spot {
            place: bach_model::PlaceId(place),
            at: bach_model::Point { x, y: 0 },
            size: bach_model::Size { width, height },
        };
        let look = |turn, shows| Look {
            scale: Scale::ONE,
            turn,
            flipped: false,
            guessed: true,
            shows,
        };
        let copy = |place| bach_model::Shows::Copy(bach_model::PlaceId(place));
        let own = bach_model::Shows::Own;
        let mut told = report(vec![1, 2, 3, 4], 0);
        told.desktop = vec![spot(4, 1024, 1024, 768), spot(1, 0, 1024, 768)];
        told.looks = vec![
            (
                bach_model::PlaceId(3),
                look(bach_model::Turn::Right, copy(1)),
            ),
            (bach_model::PlaceId(1), look(bach_model::Turn::Upright, own)),
            (
                bach_model::PlaceId(2),
                look(bach_model::Turn::Upright, copy(4)),
            ),
            (bach_model::PlaceId(4), look(bach_model::Turn::Upright, own)),
        ];
        assert!(describe(&told).contains(
            "desktop: 1 at 0,0 1024x768, 4 at 1024,0 1024x768, 2 mirrors 4, 3 mirrors 1 turned right;"
        ));
        told.desktop = vec![spot(4, 0, 1024, 768)];
        assert!(describe(&told).contains("desktop: 4 at 0,0 1024x768, 2 mirrors 4;"));
        told.looks[2].1.flipped = true;
        assert!(describe(&told).contains("desktop: 4 at 0,0 1024x768, 2 mirrors 4 flipped;"));
        told.looks[2].1.flipped = false;
        told.desktop = (0..PLACES_TOLD as u64 - 1)
            .map(|n| spot(n + 1, 0, 1, 1))
            .collect();
        let line = describe(&told);
        assert_eq!(line.matches(" at 0,0 1x1").count(), PLACES_TOLD - 1);
        assert_eq!(line.matches(" mirrors ").count(), 1);
        assert!(line.contains(", 2 mirrors 4;"));
        told.desktop = Vec::new();
        assert!(describe(&told).contains("desktop: empty;"));
    }

    #[test]
    fn unknown_arguments_are_refused() {
        assert!(parse(&args(&["--drm"])).is_err());
        assert!(parse(&args(&["--for", "10"])).is_err());
    }
}

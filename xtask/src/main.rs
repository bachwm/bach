use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask check-deps [--manifest-path PATH] [--policy PATH]\n       cargo xtask vm-test\n       cargo xtask plant-bugs [NAME]...\n       cargo xtask plant-vm-bugs [NAME]... | --part K/N\n       cargo xtask wayland-probe [--card WIDTH HEIGHT STRIDE]\n       cargo xtask wayland-lock [--tell-keys] [--in FOLDER]\n       cargo xtask guarded-lock [--in FOLDER]\n       cargo xtask guarded-login [--in FOLDER]\n       cargo xtask lock-stage [--plain] [PROGRAM ARGS]\n       cargo xtask login-stage [PROGRAM ARGS]\n       cargo xtask wayland-bar HEIGHT [--blurred]\n       cargo xtask wayland-scene\n       cargo xtask wayland-mover --still [--asked | --awake | --idle] | --part|--whole [--seconds N | --told]\n       cargo xtask wayland-delay [--seconds N]\n       cargo xtask wayland-capture [--window] [--pictures N] [--card WIDTH HEIGHT STRIDE]\n       cargo xtask wayland-wm [--hold MS] [--break-after N] [--quiet]\n       cargo xtask long-run MINUTES\n       cargo xtask wlcs [--wlcs PATH]\n       cargo xtask satellite [--to FOLDER | --test]\n       cargo xtask source [--libraries] FOLDER";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("check-deps") => check_deps(args),
        Some("vm-test") => report(xtask::vm::test(&xtask::workspace_root())),
        Some("plant-bugs") => {
            let only: Vec<String> = args.collect();
            report(xtask::plant::run(&xtask::workspace_root(), &only))
        }
        Some("plant-vm-bugs") => {
            let only: Vec<String> = args.collect();
            match only.as_slice() {
                [flag, part] if flag == "--part" => match xtask::plant_vm::Part::read(part) {
                    Ok(part) => report(xtask::plant_vm::run_part(&xtask::workspace_root(), part)),
                    Err(message) => {
                        eprintln!("xtask: {message}");
                        ExitCode::from(2)
                    }
                },
                _ => report(xtask::plant_vm::run(&xtask::workspace_root(), &only)),
            }
        }
        Some("wayland-probe") => {
            let words: Vec<String> = args.collect();
            report(xtask::probe::run(&words))
        }
        Some("wayland-lock") => report(xtask::locker::run(&args.collect::<Vec<String>>())),
        Some(xtask::guarded::COMMAND) => {
            report(xtask::guarded::run(&args.collect::<Vec<String>>()))
        }
        Some(xtask::guarded::login::COMMAND) => {
            report(xtask::guarded::login::run(&args.collect::<Vec<String>>()))
        }
        Some("lock-stage") => stage(&xtask::stage::LOCK, args),
        Some("login-stage") => stage(&xtask::stage::LOGIN, args),
        Some("wayland-bar") => report(xtask::bar::run(&args.collect::<Vec<String>>())),
        Some("wayland-scene") => report(xtask::scene::run()),
        Some("wayland-mover") => report(xtask::mover::run(&args.collect::<Vec<String>>())),
        Some("wayland-delay") => report(xtask::delay::run(&args.collect::<Vec<String>>())),
        Some("wayland-capture") => report(xtask::recorder::run(&args.collect::<Vec<String>>())),
        Some("wayland-wm") => report(xtask::wm::run(&args.collect::<Vec<String>>())),
        Some("long-run") => {
            let words: Vec<String> = args.collect();
            report(xtask::vm::long_run(&xtask::workspace_root(), &words))
        }
        Some("wlcs") => {
            let words: Vec<String> = args.collect();
            report(xtask::wlcs::run(&xtask::workspace_root(), &words))
        }
        Some("satellite") => {
            let words: Vec<String> = args.collect();
            report(xtask::satellite::run(&xtask::workspace_root(), &words))
        }
        Some("source") => {
            let words: Vec<String> = args.collect();
            report(xtask::source::run(&xtask::workspace_root(), &words))
        }
        Some("vm-guest") => {
            let words: Vec<String> = args.collect();
            match words.as_slice() {
                [bach, long, seconds] if long == xtask::guest::LONG => match seconds.parse() {
                    Ok(seconds) => report(xtask::guest::long(&PathBuf::from(bach), seconds)),
                    Err(_) => {
                        eprintln!("{USAGE}");
                        ExitCode::from(2)
                    }
                },
                [bach, rest @ ..] => match xtask::guest::Part::read(rest) {
                    Ok(part) => report(xtask::guest::run(
                        &PathBuf::from(bach),
                        part,
                        rest.iter().any(|told| told == xtask::guest::FIRST_PROBLEM),
                        xtask::guest::restarts(rest),
                    )),
                    Err(problem) => report(Err(problem)),
                },
                [] => {
                    eprintln!("{USAGE}");
                    ExitCode::from(2)
                }
            }
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn stage(stage: &xtask::stage::Stage, words: impl Iterator<Item = String>) -> ExitCode {
    let words: Vec<String> = words.collect();
    report(xtask::stage::run(&xtask::workspace_root(), stage, &words))
}

fn report(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}

fn check_deps(mut args: impl Iterator<Item = String>) -> ExitCode {
    let root = xtask::workspace_root();
    let mut manifest = root.join("Cargo.toml");
    let mut policy = root.join("architecture/dependencies.toml");
    while let Some(flag) = args.next() {
        let target = match flag.as_str() {
            "--manifest-path" => &mut manifest,
            "--policy" => &mut policy,
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        };
        match args.next() {
            Some(value) => *target = PathBuf::from(value),
            None => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    match xtask::check(&manifest, &policy) {
        Ok(found) if found.is_empty() => {
            println!("dependency boundaries hold");
            ExitCode::SUCCESS
        }
        Ok(found) => {
            for violation in &found {
                eprintln!("boundary violation: {violation}");
            }
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("check-deps failed: {message}");
            ExitCode::from(2)
        }
    }
}

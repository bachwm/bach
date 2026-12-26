use std::path::Path;
use std::process::Child;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::{Ending, POLL, SETTLE, exited, say};

pub const STARTS_WITHIN: Duration = Duration::from_secs(30);

pub fn lifetime(steps: u64, ending: &Ending) -> u64 {
    match ending {
        Ending::Signal(_) | Ending::Logout | Ending::LogoutMenu => {
            steps.saturating_add(STARTS_WITHIN.as_secs())
        }
        Ending::TimeLimit => steps,
    }
}

pub fn started(bach: &mut Child, socket: &Path, longest: Duration) -> Result<Duration, String> {
    let begun = Instant::now();
    while !socket.exists() && !exited(bach)? {
        if begun.elapsed() >= longest {
            return Err(format!(
                "bach opened no Wayland socket at {}, {} seconds after its start",
                socket.display(),
                longest.as_secs()
            ));
        }
        sleep(POLL);
    }
    Ok(begun.elapsed())
}

pub fn say_when_slow(took: Duration) {
    if took >= SETTLE {
        say(&format!(
            "vm-guest: the VM is slow: bach took {:.1} seconds to start",
            took.as_secs_f64()
        ));
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    const SHORT: Duration = Duration::from_millis(300);

    fn program(seconds: &str) -> Child {
        Command::new("sleep").arg(seconds).spawn().unwrap()
    }

    #[test]
    fn a_slow_start_takes_nothing_from_the_time_of_the_steps() {
        let slowest = STARTS_WITHIN.as_secs();
        for steps in [8, 20, 400] {
            let lives = lifetime(steps, &Ending::Signal("TERM"));
            assert!(lives - slowest >= steps);
        }
        assert_eq!(lifetime(20, &Ending::TimeLimit), 20);
    }

    #[test]
    fn a_bach_that_runs_and_opens_no_socket_is_a_problem() {
        let mut bach = program("60");
        let told = started(&mut bach, Path::new("/nowhere/wayland-1"), SHORT);
        bach.kill().unwrap();
        bach.wait().unwrap();
        assert!(
            told.unwrap_err()
                .starts_with("bach opened no Wayland socket at /nowhere/wayland-1")
        );
    }

    #[test]
    fn a_bach_that_ended_is_left_to_the_steps_of_the_test() {
        let mut bach = program("0");
        bach.wait().unwrap();
        assert!(started(&mut bach, Path::new("/nowhere/wayland-1"), SHORT).is_ok());
    }

    #[test]
    fn a_socket_that_is_there_ends_the_wait() {
        let mut bach = program("60");
        let told = started(&mut bach, Path::new("/"), Duration::ZERO);
        bach.kill().unwrap();
        bach.wait().unwrap();
        assert!(told.is_ok());
    }
}

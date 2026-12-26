use std::ffi::OsString;
use std::time::{Duration, Instant};

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bach-wm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn runnable_file(dir: &Path, name: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    let _ = std::fs::write(&path, "#!/bin/sh\n");
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
}

#[test]
fn the_terminal_variable_wins_with_its_arguments() {
    let chosen = terminal(Some(OsString::from("foot --server")), None);
    assert_eq!(chosen, vec!["foot".to_string(), "--server".to_string()]);
}

#[test]
fn an_empty_terminal_variable_is_ignored() {
    let dir = scratch("empty");
    runnable_file(&dir, "alacritty");
    let chosen = terminal(
        Some(OsString::from("  ")),
        Some(dir.clone().into_os_string()),
    );
    assert_eq!(chosen, vec!["alacritty".to_string()]);
}

#[test]
fn the_first_known_terminal_on_the_path_is_chosen() {
    let dir = scratch("path");
    runnable_file(&dir, "foot");
    runnable_file(&dir, "alacritty");
    std::fs::write(dir.join("kitty"), "not runnable").ok();
    let chosen = terminal(None, Some(dir.into_os_string()));
    assert_eq!(chosen, vec!["foot".to_string()]);
}

#[test]
fn kitty_is_the_last_resort() {
    assert_eq!(terminal(None, None), vec!["kitty".to_string()]);
}

#[test]
fn a_started_program_does_not_get_bach_s_connection_and_is_reaped() {
    let dir = scratch("start");
    let said = dir.join("said");
    let mut started = Started::default();
    let script =
        "printf '%s|%s' \"${WAYLAND_SOCKET-none}\" \"$(ps -o pgid= -p $$ | tr -d ' ')\" > \"$1\"";
    let pid = started
        .start(&[
            "sh".to_string(),
            "-c".to_string(),
            script.to_string(),
            "sh".to_string(),
            said.display().to_string(),
        ])
        .unwrap_or_default();
    let until = Instant::now() + Duration::from_secs(10);
    while started.running() > 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
        started.reap();
    }
    assert_eq!(started.running(), 0);
    let text = std::fs::read_to_string(&said).unwrap_or_default();
    assert_eq!(text, format!("none|{pid}"));
}

#[test]
fn a_program_is_started_without_wayland_socket() {
    let command = command(&["kitty".to_string()]);
    let removed = command.is_some_and(|command| {
        command
            .get_envs()
            .any(|(name, value)| name == "WAYLAND_SOCKET" && value.is_none())
    });
    assert!(removed);
}

#[test]
fn nothing_to_start_is_an_error() {
    let mut started = Started::default();
    assert!(started.start(&[]).is_err());
    assert!(started.start(&["/no/such/program".to_string()]).is_err());
}

#[test]
fn a_held_key_that_works_while_locked_cannot_fill_the_memory_with_programs() {
    let mut started = Started::default();
    let sleeps = |while_locked| Start {
        argv: vec!["sleep".to_string(), "60".to_string()],
        while_locked,
    };
    let refused: Vec<String> = (0..100)
        .filter_map(|_| started.carries_out(&sleeps(true)).err())
        .collect();
    assert_eq!(started.running(), MAX_WHILE_LOCKED);
    assert_eq!(refused.len(), 1, "said once: {refused:?}");
    assert!(started.carries_out(&sleeps(false)).is_ok());
    assert_eq!(started.running(), MAX_WHILE_LOCKED + 1);
    let _ = started.running[0].child.kill();
    let _ = started.running[0].child.wait();
    assert!(started.carries_out(&sleeps(true)).is_ok());
    assert_eq!(started.running(), MAX_WHILE_LOCKED + 1);
    assert!(started.carries_out(&sleeps(true)).is_err(), "said again");
    for one in &mut started.running {
        let _ = one.child.kill();
        let _ = one.child.wait();
    }
}

#[test]
fn the_starter_starts_programs_on_its_own_thread() {
    let dir = scratch("starter");
    let said = dir.join("said");
    let starter = Starter::new();
    let asked = starter.as_ref().map(|starter| {
        starter.start(vec![
            "sh".to_string(),
            "-c".to_string(),
            "printf started > \"$1\"".to_string(),
            "sh".to_string(),
            said.display().to_string(),
        ])
    });
    assert!(matches!(asked, Ok(Ok(()))));
    let until = Instant::now() + Duration::from_secs(10);
    while std::fs::read_to_string(&said).unwrap_or_default() != "started" && Instant::now() < until
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        std::fs::read_to_string(&said).unwrap_or_default(),
        "started"
    );
}

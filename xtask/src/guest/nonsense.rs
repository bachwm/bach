use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use super::{BLACK_BOX, RUNTIME, SOCKET, say};

const WITHIN: Duration = Duration::from_secs(5);
const WHY: &str = "was disconnected: it sent something that is no valid request";

pub(super) fn sent() -> Result<(), String> {
    let gate = Path::new(RUNTIME).join(SOCKET);
    let way = UnixStream::connect(&gate).map_err(|e| format!("cannot connect to {SOCKET}: {e}"))?;
    let_go(way, WITHIN)?;
    say("vm-guest: an app that sent nonsense was let go");
    Ok(())
}

fn let_go(mut way: UnixStream, within: Duration) -> Result<(), String> {
    let kept = || "bach keeps an app that sent nonsense".to_string();
    let until = Instant::now() + within;
    way.write_all([1_u32, 4 << 16].map(u32::to_ne_bytes).as_flattened())
        .map_err(|e| format!("cannot send nonsense: {e}"))?;
    let mut answer = [0; 256];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(kept());
        }
        way.set_read_timeout(Some(left))
            .map_err(|e| format!("cannot wait for the end: {e}"))?;
        match way.read(&mut answer) {
            Ok(0) => return Ok(()),
            Err(e) if e.kind() == ErrorKind::ConnectionReset => return Ok(()),
            Ok(_) => {}
            Err(e) if matches!(e.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock) => {}
            Err(e) => return Err(format!("cannot read the end: {e}")),
        }
    }
}

pub(super) fn unwritten(printed: &str) -> Vec<String> {
    let recording = match fs::read_to_string(BLACK_BOX) {
        Ok(recording) => recording,
        Err(e) => return vec![format!("cannot read the black box {BLACK_BOX}: {e}")],
    };
    match fs::read_to_string("/proc/self/comm") {
        Ok(name) => missing(printed, &recording, std::process::id(), name.trim_end()),
        Err(e) => vec![format!("cannot read the name of this program: {e}")],
    }
}

fn missing(printed: &str, recording: &str, process: u32, name: &str) -> Vec<String> {
    let line = format!("a Wayland client (process {process}) {WHY}");
    let mut problems = Vec::new();
    if !printed.contains(&format!("{line}; the process is {name}\n")) {
        problems.push("bach did not say which app it let go for sending nonsense".to_string());
    }
    if !recording.contains(&format!(" remark {line} #")) {
        problems.push("the black box does not say why an app was let go".to_string());
    }
    if recording.contains("the process is ") {
        problems.push("the black box holds the name of a program".to_string());
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_let_go_only_when_its_connection_ends() {
        let (ours, bach) = UnixStream::pair().unwrap();
        let soon = Duration::from_millis(50);
        assert!(let_go(ours, soon).unwrap_err().contains("keeps an app"));
        drop(bach);
        let (ours, mut bach) = UnixStream::pair().unwrap();
        bach.write_all(b"an error").unwrap();
        bach.shutdown(std::net::Shutdown::Write).unwrap();
        assert_eq!(let_go(ours, WITHIN), Ok(()));
    }

    #[test]
    fn the_log_names_the_program_and_the_black_box_does_not() {
        let line = format!("a Wayland client (process 71) {WHY}");
        let printed = format!("bach: {line}; the process is xtask\n");
        let recording = format!("7 40 remark {line} #00000000\n");
        let good = missing(&printed, &recording, 71, "xtask");
        assert!(good.is_empty(), "{good:?}");
        assert_eq!(missing(&printed, &recording, 72, "xtask").len(), 2);
        assert_eq!(missing(&printed, &recording, 71, "foot").len(), 1);
        assert_eq!(missing("", &recording, 71, "xtask").len(), 1);
        assert_eq!(missing(&printed, "", 71, "xtask").len(), 1);
        let named = format!("7 40 remark {line}; the process is xtask #00000000\n");
        assert_eq!(missing(&printed, &named, 71, "xtask").len(), 2);
    }
}

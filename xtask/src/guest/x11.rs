use std::fs::{self, Permissions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::{
    App, Ending, NO_BUS, POLL, RUNTIME, bachctl, ended, forget_layouts, plug, say, send, session,
    write_settings,
};

pub const PROGRAMS: &str = "/run/bach-vm-x11";
pub const ADDRESS: &str = ":0";
const PROGRAM: &str = "xwayland-satellite";
const STAND_IN: &str = r#"#!/bin/sh
told=/run/bach-vm-x11/told
echo "$$ $1 $2 $(readlink "/proc/$$/fd/$3") $WAYLAND_DISPLAY ${DISPLAY-none}" > "$told.new"
mv "$told.new" "$told"
exec sleep 1000
"#;
const TOLD: &str = "/run/bach-vm-x11/told";
const KNOCKS_ON: &str = "/tmp/.X11-unix/X0";
const LOCK: &str = "/tmp/.X0-lock";
const GATE: &str = "bach-x11-wayland-1";
const DISPLAY: u32 = 1;
const WHOLE: u32 = 12 << 16;
const CALLBACK: u32 = 2;
const RUN: u64 = 60;
const WITHIN: Duration = Duration::from_secs(10);
const IDLE: &str = "X11 apps: on :0; xwayland-satellite starts with the first one";
const RUNS: &str = "X11 apps: on :0; xwayland-satellite runs as process ";
const LISTENING: &str = "00010000";
const EARLY: &str = "; it ended too soon once";

pub fn put_programs() -> Result<(), String> {
    let folder = Path::new(PROGRAMS);
    fs::create_dir_all(folder).map_err(|e| format!("cannot make {PROGRAMS}: {e}"))?;
    for (name, script) in [(PROGRAM, STAND_IN), ("Xwayland", "#!/bin/sh\n")] {
        let file = folder.join(name);
        fs::write(&file, script)
            .and_then(|()| fs::set_permissions(&file, Permissions::from_mode(0o755)))
            .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    }
    Ok(())
}

pub fn path() -> String {
    let path = std::env::var("PATH").unwrap_or_default();
    format!("{PROGRAMS}:{path}")
}

pub fn opens(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    write_settings("version 1\nwindow-manager none\n")?;
    let mut last = None;
    let run = session(bach, RUN, Ending::Signal("INT"), NO_BUS, |child| {
        last = Some(knocks(bach, child)?);
        Ok(())
    });
    let mut problems = ended(run, "a stop signal");
    if let Some(process) = last {
        problems.extend(left(process));
    }
    Ok(problems)
}

fn knocks(bach: &Path, child: &mut Child) -> Result<u32, String> {
    let mut wayland = App::start(child)?;
    status_says(bach, IDLE)?;
    if Path::new(TOLD).exists() {
        return Err(format!("{PROGRAM} ran before any X11 app asked"));
    }
    let mut first = knock()?;
    let process = started()?;
    reached(&gate())?;
    status_says(bach, &format!("{RUNS}{process}"))?;
    say(&format!(
        "vm-guest: the first X11 app started {PROGRAM} as process {process}"
    ));
    send(process, "KILL")?;
    refused(&mut first)?;
    status_says(bach, &format!("{IDLE}{EARLY}"))?;
    let _second = knock()?;
    let again = started()?;
    status_says(bach, &format!("{RUNS}{again}{EARLY}"))?;
    say(&format!(
        "vm-guest: after a crash the next X11 app started {PROGRAM} again as process {again}"
    ));
    wayland.answered("X11 apps came and went")?;
    wayland.stop()?;
    Ok(again)
}

fn gate() -> PathBuf {
    Path::new(RUNTIME).join(GATE)
}

fn reached(gate: &Path) -> Result<(), String> {
    UnixStream::connect(gate).and_then(answered).map_err(|e| {
        format!(
            "{PROGRAM} cannot reach Bach through {}: {e}",
            gate.display()
        )
    })
}

fn answered(mut way: UnixStream) -> io::Result<()> {
    way.set_read_timeout(Some(WITHIN))?;
    let asks = [DISPLAY, WHOLE, CALLBACK].map(u32::to_ne_bytes);
    way.write_all(asks.as_flattened())?;
    let mut answer = [0; 12];
    way.read_exact(&mut answer)?;
    let done = [CALLBACK, WHOLE].map(u32::to_ne_bytes);
    if answer.starts_with(done.as_flattened()) {
        Ok(())
    } else {
        Err(io::Error::other(format!("it answers {answer:?}")))
    }
}

fn knock() -> Result<UnixStream, String> {
    UnixStream::connect(KNOCKS_ON).map_err(|e| format!("cannot connect to {KNOCKS_ON}: {e}"))
}

fn started() -> Result<u32, String> {
    let since = Instant::now();
    loop {
        if let Ok(told) = fs::read_to_string(TOLD) {
            fs::remove_file(TOLD).map_err(|e| format!("cannot remove {TOLD}: {e}"))?;
            let sockets = fs::read_to_string("/proc/net/unix")
                .map_err(|e| format!("cannot read the sockets: {e}"))?;
            return right(told.trim(), &sockets);
        }
        if since.elapsed() > WITHIN {
            return Err(format!(
                "no {PROGRAM} ran within {} s after an X11 app asked",
                WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
}

pub fn right(told: &str, sockets: &str) -> Result<u32, String> {
    let wrong = || format!("{PROGRAM} was started wrongly: {told:?}");
    let words: Vec<&str> = told.split(' ').collect();
    let [process, ADDRESS, "-listenfd", socket, GATE, "none"] = words.as_slice() else {
        return Err(wrong());
    };
    let inode = socket
        .strip_prefix("socket:[")
        .and_then(|rest| rest.strip_suffix(']'))
        .ok_or_else(wrong)?;
    let handed = sockets.lines().any(|line| {
        let columns: Vec<&str> = line.split_whitespace().skip(3).collect();
        matches!(columns.as_slice(), [LISTENING, _, _, row, KNOCKS_ON] if *row == inode)
    });
    if !handed {
        return Err(format!(
            "{PROGRAM} got another socket than the one that listens on {KNOCKS_ON}"
        ));
    }
    process.parse().map_err(|_| wrong())
}

fn refused(app: &mut UnixStream) -> Result<(), String> {
    app.set_read_timeout(Some(WITHIN))
        .map_err(|e| format!("cannot wait for the X11 app's end: {e}"))?;
    match app.read(&mut [0]) {
        Ok(0) => Ok(()),
        Err(error) if error.kind() == ErrorKind::ConnectionReset => Ok(()),
        other => Err(format!(
            "the X11 app that waited for {PROGRAM} was not refused when that crashed: {other:?}"
        )),
    }
}

fn status_says(bach: &Path, wanted: &str) -> Result<(), String> {
    let since = Instant::now();
    loop {
        let shown = bachctl(bach, &["status"])?;
        let line = shown.lines().find(|line| line.starts_with("X11 apps: "));
        if line == Some(wanted) {
            return Ok(());
        }
        if since.elapsed() > WITHIN {
            return Err(format!("bachctl status says {line:?}, not {wanted:?}"));
        }
        sleep(POLL);
    }
}

fn left(process: u32) -> Vec<String> {
    let since = Instant::now();
    let running = PathBuf::from(format!("/proc/{process}"));
    loop {
        let found: Vec<String> = [KNOCKS_ON.into(), LOCK.into(), gate(), running.clone()]
            .into_iter()
            .filter(|path| path.exists())
            .map(|path| format!("after Bach ended {} was still there", path.display()))
            .collect();
        if found.is_empty() || since.elapsed() > WITHIN {
            return found;
        }
        sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Shutdown;

    const SOCKETS: &str = "Num       RefCount Protocol Flags    Type St Inode Path\n\
        0000000000000000: 00000002 00000000 00010000 0001 01 4711 /tmp/.X11-unix/X0\n\
        0000000000000000: 00000003 00000000 00000000 0001 03 4712 /tmp/.X11-unix/X0\n\
        0000000000000000: 00000002 00000000 00010000 0001 01 4713 /run/other\n\
        0000000000000000: 00000003 00000000 00000000 0001 03 4714\n";

    #[test]
    fn a_way_into_bach_counts_only_when_bach_answers() {
        let nowhere = std::env::temp_dir().join(format!("bach-vm-nowhere-{}", std::process::id()));
        assert!(reached(&nowhere).is_err());
        let reaches = |answer: &[u32]| {
            let (ours, mut bach) = UnixStream::pair().unwrap();
            let answer: Vec<u8> = answer.iter().flat_map(|word| word.to_ne_bytes()).collect();
            bach.write_all(&answer).unwrap();
            bach.shutdown(Shutdown::Write).unwrap();
            let reached = answered(ours).is_ok();
            let mut asked = [0; 12];
            bach.read_exact(&mut asked).unwrap();
            let sync = [DISPLAY, WHOLE, CALLBACK].map(u32::to_ne_bytes);
            assert_eq!(asked, sync.as_flattened());
            reached
        };
        assert!(reaches(&[CALLBACK, WHOLE, 7]));
        assert!(reaches(&[CALLBACK, WHOLE, 7, DISPLAY, WHOLE | 1, CALLBACK]));
        for wrong in [
            &[CALLBACK][..],
            &[CALLBACK, WHOLE],
            &[DISPLAY, WHOLE, 7],
            &[CALLBACK, WHOLE | 1, 7],
            &[CALLBACK, 16 << 16, 7],
        ] {
            assert!(!reaches(wrong), "{wrong:?}");
        }
    }

    #[test]
    fn the_stand_in_says_whether_it_was_started_right() {
        let told = |line: &str| right(line, SOCKETS);
        assert_eq!(
            told("7 :0 -listenfd socket:[4711] bach-x11-wayland-1 none"),
            Ok(7)
        );
        for wrong in [
            "",
            "7 :1 -listenfd socket:[4711] bach-x11-wayland-1 none",
            "7 :0 -listenfd  bach-x11-wayland-1 none",
            "7 :0 -listenfd /dev/null bach-x11-wayland-1 none",
            "7 :0 -listenfd socket:[4712] bach-x11-wayland-1 none",
            "7 :0 -listenfd socket:[4713] bach-x11-wayland-1 none",
            "7 :0 -listenfd socket:[4714] bach-x11-wayland-1 none",
            "7 :0 -listenfd socket:[4711] wayland-1 none",
            "7 :0 -listenfd socket:[4711] bach-x11-wayland-1 :0",
            "x :0 -listenfd socket:[4711] bach-x11-wayland-1 none",
        ] {
            assert!(told(wrong).is_err(), "{wrong:?}");
        }
    }
}

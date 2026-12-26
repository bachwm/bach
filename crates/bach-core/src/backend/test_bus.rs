use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

static FOLDERS: AtomicU32 = AtomicU32::new(0);

pub struct Bus {
    daemon: Child,
    folder: PathBuf,
}

pub fn folder() -> PathBuf {
    let number = FOLDERS.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("bach-logind-{}-{number}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

pub fn address(folder: &std::path::Path) -> String {
    format!("unix:path={}", folder.join("bus").display())
}

impl Bus {
    #[expect(
        clippy::disallowed_methods,
        reason = "only these tests start a program; a bus started while a lock arrives can hold it, a known small risk of a random failure here (ADR 0032)"
    )]
    pub fn start(folder: PathBuf) -> Bus {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--nopidfile", "--print-address"])
            .arg(format!("--address={}", address(&folder)))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("these tests need dbus-daemon");
        let mut ready = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        assert!(
            ready.starts_with("unix:path="),
            "dbus-daemon said {ready:?}"
        );
        Bus { daemon, folder }
    }

    pub fn address(&self) -> String {
        address(&self.folder)
    }

    pub fn stop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        self.stop();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

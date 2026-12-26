use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::time::Duration;

use crate::say;

pub const TERMINALS: [&str; 3] = ["kitty", "foot", "alacritty"];
pub const MAX_RUNNING: usize = 256;
pub const MAX_WHILE_LOCKED: usize = 16;
pub const MAX_WAITING: usize = 64;
pub const REAP_EVERY: Duration = Duration::from_secs(1);
const GONE: &str = "the thread that starts programs is gone";

pub fn terminal(variable: Option<OsString>, path: Option<OsString>) -> Vec<String> {
    if let Some(words) = variable
        .and_then(|text| text.into_string().ok())
        .map(|text| {
            text.split_whitespace()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|words| !words.is_empty())
    {
        return words;
    }
    let dirs: Vec<PathBuf> = path
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let found = TERMINALS
        .iter()
        .find(|name| dirs.iter().any(|dir| runnable(&dir.join(name))));
    vec![found.copied().unwrap_or("kitty").to_string()]
}

fn runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

pub fn command(argv: &[String]) -> Option<Command> {
    let (program, args) = argv.split_first()?;
    let mut command = Command::new(program);
    command
        .args(args)
        .env_remove("WAYLAND_SOCKET")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    Some(command)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    pub argv: Vec<String>,
    pub while_locked: bool,
}

struct Running {
    child: Child,
    while_locked: bool,
}

#[derive(Default)]
pub struct Started {
    running: Vec<Running>,
    crowded: bool,
}

impl Started {
    pub fn start(&mut self, argv: &[String]) -> Result<u32, String> {
        self.begin(argv, false)
    }

    fn begin(&mut self, argv: &[String], while_locked: bool) -> Result<u32, String> {
        self.reap();
        if self.running.len() >= MAX_RUNNING {
            return Err(format!(
                "{MAX_RUNNING} programs started by bach-wm still run; not starting another"
            ));
        }
        let mut command = command(argv).ok_or("nothing to start")?;
        let child = command
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", command.get_program().display()))?;
        let pid = child.id();
        self.running.push(Running {
            child,
            while_locked,
        });
        Ok(pid)
    }

    fn carries_out(&mut self, start: &Start) -> Result<(), String> {
        if !start.while_locked {
            return self.start(&start.argv).map(|_| ());
        }
        self.reap();
        let known = self.running.iter().filter(|one| one.while_locked).count();
        let crowded = known >= MAX_WHILE_LOCKED;
        let was = std::mem::replace(&mut self.crowded, crowded);
        if crowded && was {
            return Ok(());
        }
        if crowded {
            return Err(format!(
                "{MAX_WHILE_LOCKED} programs of keys that work while locked still run; such keys start nothing until one of them ends"
            ));
        }
        self.begin(&start.argv, true).map(|_| ())
    }

    pub fn reap(&mut self) {
        self.running
            .retain_mut(|one| matches!(one.child.try_wait(), Ok(None)));
    }

    pub fn running(&self) -> usize {
        self.running.len()
    }
}

#[derive(Clone)]
pub struct Starter {
    asks: SyncSender<Start>,
}

impl Starter {
    #[cfg(test)]
    pub(crate) fn asking(asks: SyncSender<Start>) -> Starter {
        Starter { asks }
    }

    pub fn new() -> Result<Starter, String> {
        let (asks, heard) = sync_channel(MAX_WAITING);
        std::thread::Builder::new()
            .name("bach-wm-starts".to_string())
            .spawn(move || starts(&heard))
            .map_err(|e| format!("cannot make the thread that starts programs: {e}"))?;
        Ok(Starter { asks })
    }

    pub fn start(&self, argv: Vec<String>) -> Result<(), String> {
        self.asks_for(Start {
            argv,
            while_locked: false,
        })
    }

    pub fn start_while_locked(&self, argv: Vec<String>) -> Result<(), String> {
        self.asks_for(Start {
            argv,
            while_locked: true,
        })
    }

    fn asks_for(&self, start: Start) -> Result<(), String> {
        self.asks.try_send(start).map_err(|error| match error {
            TrySendError::Full(_) => {
                format!("{MAX_WAITING} programs already wait to be started; not starting another")
            }
            TrySendError::Disconnected(_) => GONE.to_string(),
        })
    }

    pub fn start_when_free(&self, argv: Vec<String>) -> Result<(), String> {
        let start = Start {
            argv,
            while_locked: false,
        };
        self.asks.send(start).map_err(|_| GONE.to_string())
    }
}

fn starts(heard: &Receiver<Start>) {
    let mut started = Started::default();
    loop {
        match heard.recv_timeout(REAP_EVERY) {
            Ok(start) => {
                if let Err(error) = started.carries_out(&start) {
                    say(&error);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        started.reap();
    }
}

#[cfg(test)]
mod tests;

use super::*;

pub(super) const EXAMINED_WITHIN: Duration = Duration::from_secs(30);
pub(super) const SHOT_SIZE: (u32, u32) = (1024, 768);
pub(super) const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
pub(super) const WATCHED_AT_MOST: usize = 10;
pub(super) fn the_doctor_knows_the_running_bach(bach: &Path) -> Result<(), String> {
    let told = bachctl_within(EXAMINED_WITHIN, bach, &["doctor"]).unwrap_or_else(|text| text);
    let wanted = [
        "Bach runs as process ",
        "the Bach that runs is the installed one",
        "\nGraphics\n",
        " not checked\n",
    ];
    match wanted.iter().find(|part| !told.contains(**part)) {
        None => Ok(()),
        Some(part) => Err(format!("bachctl doctor does not say {part:?}: {told}")),
    }
}

pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(..8)? != PNG_SIGNATURE || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let word = |at: usize| -> Option<u32> {
        let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(four))
    };
    Some((word(16)?, word(20)?))
}

pub(super) fn shots_taken(bach: &Path, screens: usize) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(SHOTS);
    std::fs::create_dir_all(SHOTS).map_err(|e| format!("cannot make {SHOTS}: {e}"))?;
    let told = bachctl(bach, &["screenshot", SHOTS])?;
    let written: Vec<&str> = told
        .lines()
        .filter_map(|line| line.rsplit_once(": ").map(|(_, path)| path))
        .collect();
    if written.len() != screens {
        return Err(format!(
            "bachctl screenshot wrote {} pictures for {screens} lit screens: {told:?}",
            written.len()
        ));
    }
    for path in written {
        let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
        let size = png_size(&bytes);
        if size != Some(SHOT_SIZE) {
            return Err(format!(
                "bachctl screenshot wrote {path} as {size:?}, not a PNG of {SHOT_SIZE:?}"
            ));
        }
    }
    say(&format!(
        "vm-guest: bachctl screenshot wrote a {}x{} PNG for each of the {screens} lit screens",
        SHOT_SIZE.0, SHOT_SIZE.1
    ));
    Ok(())
}

pub(super) fn state_told(bach: &Path) -> Result<serde_json::Value, String> {
    let line = bachctl(bach, &["state"])?;
    let told: serde_json::Value = serde_json::from_str(&line)
        .map_err(|e| format!("bachctl state printed no JSON ({e}): {line:?}"))?;
    told.get("state")
        .cloned()
        .ok_or_else(|| format!("bachctl state printed no state: {line:?}"))
}

pub(super) struct Watching {
    pub(super) child: Child,
    pub(super) lines: Receiver<String>,
    pub(super) told: Vec<serde_json::Value>,
}

impl Watching {
    pub(super) fn start(bach: &Path) -> Result<Watching, String> {
        let mut child = Command::new(bach.with_file_name("bachctl"))
            .arg("watch")
            .env_clear()
            .env("XDG_RUNTIME_DIR", RUNTIME)
            .env("WAYLAND_DISPLAY", SOCKET)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start bachctl watch: {e}"))?;
        let lines = lines_of(child.stdout.take(), WATCHED_AT_MOST);
        let mut watching = Watching {
            child,
            lines,
            told: Vec::new(),
        };
        watching.tells_the_trial("/state/trial", serde_json::Value::Null)?;
        Ok(watching)
    }

    pub(super) fn tells_the_trial(
        &mut self,
        at: &str,
        wanted: serde_json::Value,
    ) -> Result<(), String> {
        let until = Instant::now() + SETTLE;
        while self.told.len() < WATCHED_AT_MOST {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let Ok(line) = self.lines.recv_timeout(left) else {
                break;
            };
            let told: serde_json::Value = serde_json::from_str(&line)
                .map_err(|e| format!("bachctl watch printed no JSON ({e}): {line:?}"))?;
            let found = says(&told, at, wanted.clone());
            self.told.push(told);
            if found {
                return Ok(());
            }
        }
        Err(format!(
            "bachctl watch did not say {wanted} at {at} within {} seconds and {WATCHED_AT_MOST} states: {:?}",
            SETTLE.as_secs(),
            self.told
        ))
    }

    pub(super) fn told_the_trial(mut self) -> Result<(), String> {
        self.tells_the_trial("/state/trial/number", 1.into())?;
        self.tells_the_trial("/state/trial", serde_json::Value::Null)?;
        say(&format!(
            "vm-guest: bachctl watch told a trial and its end in {} states",
            self.told.len()
        ));
        Ok(())
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(super) fn seventeen_watch_one_after_another(bach: &Path) -> Result<(), String> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(
            "for turn in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17; do \"$1\" watch | head -n 1; done",
        )
        .arg("sh")
        .arg(bach.with_file_name("bachctl"))
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .env("WAYLAND_DISPLAY", SOCKET)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start sh: {e}"))?;
    let lines = child.stdout.take().map(drain);
    finish(&mut child, Instant::now() + SETTLE)
        .map_err(|e| format!("`bachctl watch | head -n 1` did not end 17 times: {e}"))?;
    let text = collect(lines);
    let states = text
        .lines()
        .filter(|line| line.starts_with("{\"state\":"))
        .count();
    if states == 17 {
        Ok(())
    } else {
        Err(format!(
            "`bachctl watch | head -n 1` told {states} states in 17 turns: {text:?}"
        ))
    }
}

pub(super) fn says(
    told: &serde_json::Value,
    path: &str,
    wanted: impl Into<serde_json::Value>,
) -> bool {
    told.pointer(path) == Some(&wanted.into())
}

pub(super) fn status(bach: &Path) -> Result<String, String> {
    bachctl(bach, &["status"])
}

pub(super) fn bachctl(bach: &Path, words: &[&str]) -> Result<String, String> {
    bachctl_within(ANSWERED_WITHIN, bach, words)
}

pub(super) fn bachctl_within(
    patience: Duration,
    bach: &Path,
    words: &[&str],
) -> Result<String, String> {
    let asked = words.join(" ");
    let bachctl = bach.with_file_name("bachctl");
    let mut child = Command::new(&bachctl)
        .args(words)
        .env_clear()
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .env("WAYLAND_DISPLAY", SOCKET)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", bachctl.display()))?;
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let ended = finish(&mut child, Instant::now() + patience);
    let text = collect(stdout);
    let complaint = collect(stderr);
    match ended {
        Ok(ended) if ended.success() => Ok(text),
        Ok(ended) => Err(format!(
            "bachctl {asked} failed ({ended}): {text}{complaint}"
        )),
        Err(_) => Err(format!(
            "bachctl {asked} did not end within {} seconds",
            patience.as_secs()
        )),
    }
}

pub(super) fn runtime() -> Result<(), String> {
    let folder = Path::new(RUNTIME);
    make(folder)?;
    fs::set_permissions(folder, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("cannot keep {RUNTIME} to its owner: {e}"))
}
